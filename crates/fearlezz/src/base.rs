//! The base commit a change is compared with, opened once per command: its checkout, its
//! config and the hold that keeps other commands from removing the checkout. The floor, the
//! look and red before green borrow it instead of each opening their own.

use std::cell::{RefCell, RefMut};
use std::fs;
use std::rc::Rc;

use anyhow::{Context as _, Result};

use crate::action::Workflow;
use crate::config::{Config, DEFAULT_BASE, Env, FILE};
use crate::git::Git;
use crate::lease::Lease;
use crate::state::Worktree;

/// The base commits a command reached, each opened on first use. A command about one piece
/// of work reaches one; listing every journal may reach one per worktree.
#[derive(Default)]
pub(crate) struct Bases {
    open: RefCell<Vec<Rc<Base>>>,
}

impl Bases {
    /// The base `commit`, checked out in the per user cache (see [`Git::bases_dir`]) the
    /// first time it is asked for.
    pub(crate) fn at(&self, git: &Git, commit: &str) -> Result<Rc<Base>> {
        if let Some(base) = self.open.borrow().iter().find(|b| b.commit == commit) {
            return Ok(Rc::clone(base));
        }
        let base = Rc::new(Base::open(git, commit)?);
        self.open.borrow_mut().push(Rc::clone(&base));
        Ok(base)
    }

    /// The branch the change in `git` is compared with. Its own `written` base is only a
    /// claim: a change that named itself there would be compared with itself, and nothing it
    /// weakens would show. So the config of the branch it left says it: the pull request's
    /// target, which GitHub names, else the default branch of `origin` or of the event, else
    /// `main`. `written` counts where something else vouches for it ([`Bases::vouched`]), and
    /// where there is nothing to ask: no such branch here, or none of its config.
    pub(crate) fn branch(&self, git: &Git, written: &str, workflow: &Workflow) -> Result<String> {
        if self.vouched(git, written, workflow)? {
            return Ok(written.to_string());
        }
        let target = workflow.target();
        if let Some(target) = target {
            // Another branch in its place would judge the change by the wrong config.
            git.base_commit(target)?;
        }
        let default = git.default_branch();
        let left = [
            target,
            default.as_deref(),
            workflow.default_branch(),
            Some(DEFAULT_BASE),
        ]
        .into_iter()
        .flatten()
        .find_map(|branch| Some((branch, git.merge_base(branch)?)));
        let Some((branch, commit)) = left else {
            return Ok(written.to_string());
        };
        Ok(match self.said_at(git, &commit) {
            // It names none and there is no `main`: only a change can name the first one.
            Ok(Some(said)) if said == DEFAULT_BASE && git.merge_base(&said).is_none() => {
                written.to_string()
            }
            Ok(Some(said)) => said,
            Ok(None) => written.to_string(),
            // A change that repairs a config that does not load must still be able to work.
            // Compared with that very branch, its floor reports the error, so nothing passes.
            Err(_) => branch.to_string(),
        })
    }

    /// Whether something besides the change says that `written` is its base: its pull request
    /// goes into it; a push proves it and GitHub protects it; or, away from GitHub, the branch
    /// `origin` has by that name says so too, as a maintenance branch does. A run on GitHub
    /// for no pull request takes no branch's own word: a run started by hand on a change's
    /// branch would prove the commit its pull request shows.
    fn vouched(&self, git: &Git, written: &str, workflow: &Workflow) -> Result<bool> {
        if let Some(target) = workflow.target() {
            return Ok(target == written);
        }
        if workflow.actions {
            return Ok(workflow.protected_branch() == Some(written));
        }
        let Some(commit) = git.merge_base_on_origin(written) else {
            return Ok(false);
        };
        let Some(text) = git.text_at(&commit, FILE)? else {
            return Ok(false);
        };
        let said = toml::from_str::<toml::Table>(&text)
            .is_ok_and(|t| t.get("base").and_then(toml::Value::as_str) == Some(written));
        Ok(said)
    }

    /// The base branch the config of `commit` says, None when it has no config. Read from its
    /// text alone, without a checkout, unless a piece of the project's could say it.
    fn said_at(&self, git: &Git, commit: &str) -> Result<Option<String>> {
        let Some(text) = git.text_at(commit, FILE)? else {
            return Ok(None);
        };
        let table: toml::Table =
            toml::from_str(&text).with_context(|| format!("in {FILE} at {commit}"))?;
        if let Some(base) = table.get("base").and_then(toml::Value::as_str) {
            return Ok(Some(base.to_string()));
        }
        if crate::presets::only_built_in(&table) {
            return Ok(Some(DEFAULT_BASE.to_string()));
        }
        let base = self.at(git, commit)?;
        Ok(base.config.as_ref().map(|c| c.base_written.clone()))
    }
}

/// The base commit in its plain checkout.
pub(crate) struct Base {
    pub commit: String,
    /// Its `fearlezz.toml`, None when it has none.
    pub config: Option<Config>,
    git: Git,
    /// The checkout as a place to run checks, read the first time a check runs there.
    plain: RefCell<Option<Checkout>>,
    /// Keeps other commands from removing the checkout while this one uses it.
    _hold: Lease,
}

impl Base {
    fn open(git: &Git, commit: &str) -> Result<Base> {
        let (base, hold) = git.base_worktree(commit, "")?;
        let config = if base.root.join(FILE).exists() {
            Some(Config::load(&base.root, &git.common)?)
        } else {
            None
        };
        Ok(Base {
            commit: commit.to_string(),
            config,
            git: base,
            plain: RefCell::new(None),
            _hold: hold,
        })
    }

    /// The base commit's own `[env]`: its code ran in that environment, so its checkouts are
    /// prepared, their services run and their checks run inside its shell by it, never by
    /// the change's. Empty when it has no config.
    pub(crate) fn env(&self) -> &Env {
        static NONE: std::sync::LazyLock<Env> = std::sync::LazyLock::new(Env::default);
        self.config.as_ref().map_or(&NONE, |c| &c.env)
    }

    /// The plain checkout to run checks in, compared by `head`. Look and red before green
    /// share it, so it is prepared once per command.
    pub(crate) fn plain(&self, head: &Config) -> Result<RefMut<'_, Checkout>> {
        let mut plain = self.plain.borrow_mut();
        let checkout = match plain.take() {
            Some(checkout) => checkout,
            None => Checkout::new(self.read(self.git.clone(), head)?, None),
        };
        Ok(RefMut::map(plain, |p| p.insert(checkout)))
    }

    /// A checkout of its own, told apart by `name`, with `files` laid over it (None removes
    /// one). Red before green runs the change's tests there; the plain checkout never holds
    /// them.
    pub(crate) fn overlay(
        &self,
        git: &Git,
        head: &Config,
        name: &str,
        files: Vec<(&String, Option<Vec<u8>>)>,
    ) -> Result<Checkout> {
        let (over, hold) = git.base_worktree(&self.commit, name)?;
        for (path, content) in files {
            let to = over.root.join(path);
            match content {
                Some(bytes) => {
                    if let Some(dir) = to.parent() {
                        fs::create_dir_all(dir)?;
                    }
                    fs::write(&to, bytes)?;
                }
                None if to.exists() => fs::remove_file(&to)?,
                None => {}
            }
        }
        Ok(Checkout::new(self.read(over, head)?, Some(hold)))
    }

    fn read(&self, git: Git, head: &Config) -> Result<Worktree> {
        Worktree::read_in(git, head, self.env())
    }
}

/// A checkout of the base commit that checks run in.
pub(crate) struct Checkout {
    pub wt: Worktree,
    pub prepared: bool,
    /// An overlay's own hold; the plain checkout is held by its [`Base`].
    _hold: Option<Lease>,
}

impl Checkout {
    fn new(wt: Worktree, hold: Option<Lease>) -> Checkout {
        Checkout {
            wt,
            prepared: false,
            _hold: hold,
        }
    }
}
