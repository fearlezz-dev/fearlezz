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
    /// weakens would show. So the config of the branch it left says it: the one GitHub names
    /// (the pull request's target, else the default branch), else the default branch of
    /// `origin`, else `main`. `written` counts where something else vouches for it
    /// ([`Bases::vouched`]), and where nobody else names one. The branch may not be here:
    /// then comparing with it is the error ([`Git::base_commit`]), so a command that compares
    /// nothing still runs.
    pub(crate) fn branch(&self, git: &Git, written: &str, workflow: &Workflow) -> String {
        if self.vouched(git, written, workflow) {
            return written.to_string();
        }
        let target = workflow.target();
        // One that is here but shares no history is an error too, not leave to name another.
        let here = |branch: &String| git.has_branch(branch);
        let github = target.or(workflow.default_branch()).map(str::to_string);
        let Some(left) = github
            .or_else(|| git.default_branch().filter(here))
            .or_else(|| Some(DEFAULT_BASE.to_string()).filter(here))
        else {
            return written.to_string();
        };
        let Some(commit) = git.merge_base(&left) else {
            return left;
        };
        match self.said_at(git, &commit) {
            // It names none and there is no `main`: a change can name the first one, that
            // branch alone. One that names none either gets the error that asks for it.
            Ok(Said::Nothing) if git.merge_base(DEFAULT_BASE).is_none() => {
                if written == DEFAULT_BASE {
                    written.to_string()
                } else {
                    left
                }
            }
            Ok(Said::Nothing) => DEFAULT_BASE.to_string(),
            // It names one that is gone, which this change repairs.
            Ok(Said::Base(said)) if said != written && !here(&said) => left,
            Ok(Said::Base(said)) => said,
            Ok(Said::NoConfig) => target.unwrap_or(written).to_string(),
            // A change that repairs a config that does not load must still be able to work.
            // Compared with that very branch, its floor reports the error, so nothing passes.
            Err(_) => left,
        }
    }

    /// Whether something besides the change says that `written` is its base: its pull request
    /// goes into it; a push proves it and GitHub protects it; or, away from GitHub, the branch
    /// a remote has by that name says so too, as a maintenance branch does. A run on GitHub
    /// for no pull request takes no unprotected branch's own word: a run started by hand on a
    /// change's branch would prove the commit its pull request shows. `origin/x` names `x`.
    fn vouched(&self, git: &Git, written: &str, workflow: &Workflow) -> bool {
        let branch = plain(written);
        if let Some(target) = workflow.target() {
            return target == branch;
        }
        if workflow.actions {
            return workflow.protected_branch() == Some(branch);
        }
        // A config that does not load says nothing. Nor does one that names none, or a `main`
        // like that would vouch for a change that drops the base its own branch names.
        git.merge_base_on_remote(branch).is_some_and(|commit| {
            matches!(self.said_at(git, &commit), Ok(Said::Base(said)) if plain(&said) == branch)
        })
    }

    /// The proof host a change compared with `commit` trusts: the one the config of that commit
    /// names, None when it turned the host off. In CI that host takes the run, gets a token
    /// made for it alone and is asked whether an admin accepted what the change weakens. The
    /// one the change itself names gets nothing before it is merged, or a change could bring a
    /// host that accepts it. Only where `commit` has no config, so no floor and nothing to
    /// accept, does the change's `own` config count.
    ///
    /// Read from the config's text alone, without a checkout, unless a piece of the project's
    /// could name it.
    pub(crate) fn proof_host(
        &self,
        git: &Git,
        commit: &str,
        own: &Config,
    ) -> Result<Option<String>> {
        let Some(text) = git.text_at(commit, FILE)? else {
            return Ok(own.proof_host());
        };
        let table: toml::Table =
            toml::from_str(&text).with_context(|| format!("in {FILE} at {commit}"))?;
        if crate::presets::only_built_in(&table) {
            return crate::config::proof_host_of(&table);
        }
        let base = self.at(git, commit)?;
        Ok(base.config.as_ref().unwrap_or(own).proof_host())
    }

    /// What the config of `commit` says the base branch is. Read from its text alone, without
    /// a checkout, unless a piece of the project's could name it.
    fn said_at(&self, git: &Git, commit: &str) -> Result<Said> {
        let Some(text) = git.text_at(commit, FILE)? else {
            return Ok(Said::NoConfig);
        };
        let table: toml::Table =
            toml::from_str(&text).with_context(|| format!("in {FILE} at {commit}"))?;
        let said = Said::by(&table);
        if matches!(said, Said::Base(_)) || crate::presets::only_built_in(&table) {
            return Ok(said);
        }
        let base = self.at(git, commit)?;
        Ok(base
            .config
            .as_ref()
            .map_or(Said::NoConfig, |c| Said::by(c.table())))
    }
}

/// The branch `base` names, without the remote it may name it by: `origin/main` is `main`.
pub(crate) fn plain(base: &str) -> &str {
    base.strip_prefix("origin/").unwrap_or(base)
}

/// What a commit's config says the base branch is.
enum Said {
    Base(String),
    /// It names none, which means `main`.
    Nothing,
    NoConfig,
}

impl Said {
    fn by(config: &toml::Table) -> Said {
        match config.get("base").and_then(toml::Value::as_str) {
            Some(base) => Said::Base(base.to_string()),
            None => Said::Nothing,
        }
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
