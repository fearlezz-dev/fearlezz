//! The few facts Fearlezz needs from git, read through the git CLI.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context as _, Result};

use crate::lease::{Lease, Mode};

/// How many days a remote's branch may go unheard of before a command says so: longer than a
/// weekend or a few days off.
const OLD_BASE: i64 = 7;

/// A remote's `url` as `FETCH_HEAD` writes it, for comparing the two: without who signs in and
/// a `.git` at its end, and here without its scheme.
fn address(url: &str) -> &str {
    let url = url.trim();
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let host = rest.split('/').next().unwrap_or(rest);
    let rest = host
        .rfind('@')
        .and_then(|at| rest.get(at + 1..))
        .unwrap_or(rest);
    let rest = rest.trim_end_matches('/');
    rest.strip_suffix(".git").unwrap_or(rest)
}

/// Where a change left its base branch: that branch's full ref, and the commit.
struct Left {
    full: String,
    /// The remote whose copy it is; none for a local branch.
    remote: Option<String>,
    commit: String,
}

#[derive(Clone)]
pub(crate) struct Git {
    /// The worktree root.
    pub root: PathBuf,
    /// The git folder shared by every worktree; journals and results live here.
    pub common: PathBuf,
}

impl Git {
    pub(crate) fn discover(cwd: &Path) -> Result<Git> {
        let out = run_git(
            cwd,
            &[
                "rev-parse",
                "--path-format=absolute",
                "--show-toplevel",
                "--git-common-dir",
            ],
            &[],
        )
        .context("Fearlezz runs inside a git repository")?;
        let mut lines = out.lines();
        let root = PathBuf::from(lines.next().context("no worktree root")?);
        let common = PathBuf::from(lines.next().context("no git folder")?);
        Ok(Git { root, common })
    }

    fn git(&self, args: &[&str]) -> Result<String> {
        run_git(&self.root, args, &[])
    }

    pub(crate) fn branch(&self) -> Result<String> {
        self.git(&["symbolic-ref", "--short", "-q", "HEAD"])
            .map(|s| s.trim().to_string())
            .context("HEAD is detached; Fearlezz keeps a journal per branch, so switch to one")
    }

    /// The default branch of `origin`, as its clone noted it. None once `origin` no longer has
    /// that branch: a rename leaves the note as it was.
    pub(crate) fn default_branch(&self) -> Option<String> {
        let head = self
            .git(&["symbolic-ref", "-q", "refs/remotes/origin/HEAD"])
            .ok()?;
        let name = head.trim().strip_prefix("refs/remotes/origin/")?;
        self.has(head.trim()).then(|| name.to_string())
    }

    /// The text of `path` in `commit`, None when it has no such file.
    pub(crate) fn text_at(&self, commit: &str, path: &str) -> Result<Option<String>> {
        let listed = self.git(&["ls-tree", "--name-only", "--full-tree", commit, "--", path])?;
        if listed.trim().is_empty() {
            return Ok(None);
        }
        self.git(&["show", &format!("{commit}:{path}")]).map(Some)
    }

    /// The text of `path` in `commit` as far as it is text, None when it has no such file: a
    /// submodule and a folder are none.
    pub(crate) fn lossy_at(&self, commit: &str, path: &str) -> Result<Option<String>> {
        // `mode type hash`, a tab and the path.
        let listed = self.git(&["ls-tree", "--full-tree", commit, "--", path])?;
        if listed.split_whitespace().nth(1) != Some("blob") {
            return Ok(None);
        }
        let mut show = Command::new("git");
        show.args(["show", &format!("{commit}:{path}")])
            .current_dir(&self.root);
        let text = crate::process::read(&mut show, None)?;
        Ok(Some(String::from_utf8_lossy(&text).into_owned()))
    }

    /// Each file that git sees as renamed since `from`, the base commit, changed or not, with
    /// the path it had there.
    pub(crate) fn renamed(&self, from: &str) -> Result<BTreeMap<String, String>> {
        self.renames(from, "-M")
    }

    /// Those of [`Git::renamed`] whose content is byte for byte as it was there; committed or
    /// staged, as git sees no other new file.
    pub(crate) fn moved(&self, from: &str) -> Result<BTreeMap<String, String>> {
        self.renames(from, "-M100%")
    }

    fn renames(&self, from: &str, alike: &str) -> Result<BTreeMap<String, String>> {
        let diff = self.git(&[
            "diff",
            "--name-status",
            alike,
            "--diff-filter=R",
            "--no-ext-diff",
            "-z",
            from,
        ])?;
        let mut fields = diff.split('\0');
        let mut renamed = BTreeMap::new();
        while let (Some(_), Some(old), Some(new)) = (fields.next(), fields.next(), fields.next()) {
            renamed.insert(new.to_owned(), old.to_owned());
        }
        Ok(renamed)
    }

    /// `owner/name` of the repository on GitHub that `origin` points at, if it does.
    pub(crate) fn github_repository(&self) -> Option<String> {
        let url = self.git(&["remote", "get-url", "origin"]).ok()?;
        github_slug(url.trim())
    }

    /// Whether every remote, if there is any, is a folder on this machine.
    pub(crate) fn only_on_this_machine(&self) -> bool {
        self.git(&["remote", "-v"]).is_ok_and(|remotes| {
            remotes
                .lines()
                .filter_map(|line| line.split_once('\t'))
                .all(|(_, url)| ["/", ".", "file://"].iter().any(|p| url.starts_with(p)))
        })
    }

    /// The tags `origin` has now, asked over the network and never answered by a prompt.
    pub(crate) fn origin_tags(&self) -> Result<Vec<String>> {
        let mut cmd = Command::new("git");
        cmd.args(["ls-remote", "--tags", "--refs", "origin"])
            .current_dir(&self.root)
            .env("GIT_TERMINAL_PROMPT", "0");
        let out = crate::process::read(&mut cmd, Some(Duration::from_secs(30)))?;
        Ok(String::from_utf8(out)?
            .lines()
            .filter_map(|l| Some(l.split_once("refs/tags/")?.1.to_string()))
            .collect())
    }

    /// Every file in the worktree that git would track: committed, changed or new, not ignored.
    pub(crate) fn files(&self) -> Result<Vec<String>> {
        let out = self.git(&[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])?;
        let mut files: Vec<String> = out
            .split('\0')
            .filter(|p| !p.is_empty() && self.root.join(p).is_file())
            .map(String::from)
            .collect();
        files.sort();
        files.dedup();
        Ok(files)
    }

    /// Paths that differ from `from`, the base commit, including uncommitted, new and deleted
    /// files. On the base branch itself, those are the commits no remote has yet and
    /// uncommitted changes.
    pub(crate) fn changed(&self, from: &str) -> Result<BTreeSet<String>> {
        let mut paths: BTreeSet<String> = BTreeSet::new();
        let diff = self.git(&["diff", "--name-only", "--no-renames", "-z", from])?;
        let new = self.git(&["ls-files", "-z", "--others", "--exclude-standard"])?;
        for p in diff.split('\0').chain(new.split('\0')) {
            if !p.is_empty() {
                paths.insert(p.to_string());
            }
        }
        Ok(paths)
    }

    /// The files committed or staged since `from`, the base commit, whose content is as it was
    /// there: only moved, or with another mode.
    pub(crate) fn same_content(&self, from: &str) -> Result<BTreeSet<String>> {
        let diff = self.git(&["diff", "--numstat", "-M100%", "--no-ext-diff", "-z", from])?;
        let mut same = BTreeSet::new();
        let mut fields = diff.split('\0');
        while let Some(entry) = fields.next() {
            // `added deleted path`, or for a move an empty path and then the old and the new.
            let Some((counts, path)) = entry.rsplit_once('\t') else {
                continue;
            };
            let path = if path.is_empty() {
                fields.nth(1).unwrap_or_default()
            } else {
                path
            };
            if counts == "0\t0" {
                same.insert(path.to_string());
            }
        }
        Ok(same)
    }

    /// The files that lost lines since `from`, the base commit, one that moved or went too.
    pub(crate) fn lost_lines(&self, from: &str) -> Result<Vec<String>> {
        let diff = self.git(&[
            "diff",
            "--numstat",
            "--no-renames",
            "--no-ext-diff",
            "-z",
            from,
        ])?;
        let lost = |entry: &str| {
            let (_, rest) = entry.split_once('\t')?;
            let (deleted, path) = rest.split_once('\t')?;
            (deleted != "0" && deleted != "-").then(|| path.to_owned())
        };
        Ok(diff.split('\0').filter_map(lost).collect())
    }

    /// The lines that differ from `from`, the base commit, for judging findings.
    pub(crate) fn changed_lines(&self, from: &str) -> Result<crate::findings::Changed> {
        // Fixed prefixes: the developer's diff settings (noprefix, mnemonicPrefix) must not
        // change how paths are read.
        let diff = self.git(&[
            "-c",
            "core.quotePath=false",
            "diff",
            "-U0",
            "--no-color",
            "--no-renames",
            "--no-ext-diff",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            from,
        ])?;
        let new: Vec<String> = self
            .git(&["ls-files", "-z", "--others", "--exclude-standard"])?
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(String::from)
            .collect();
        let all = self.changed(from)?;
        Ok(crate::findings::Changed::from_diff(&diff, &new, &all))
    }

    /// The base commit: where this branch left the base branch `base`, or an error saying the
    /// base branch is missing, since guessing would make every change look untouched.
    pub(crate) fn base_commit(&self, base: &str) -> Result<String> {
        self.merge_base(base).with_context(|| {
            if self.has_branch(base) {
                return format!(
                    "this work shares no history with the base branch {base} here: a shallow \
                     checkout needs git fetch --unshallow, and work that started apart from \
                     {base} has nothing to be compared with"
                );
            }
            format!(
                "the base branch {base} is not here (not on any remote, nor as a local branch); fetch \
                 it with its history (fetch-depth: 0 for actions/checkout), or, when this work \
                 goes into another branch, set base = \"<branch>\" in fearlezz.toml"
            )
        })
    }

    /// The short id of the commit checked out.
    pub(crate) fn head(&self) -> Result<String> {
        Ok(self.git(&["rev-parse", "HEAD"])?.trim().to_string())
    }

    pub(crate) fn head_short(&self) -> Result<String> {
        self.short("HEAD")
    }

    /// The commits since `commit` up to HEAD, oldest first, without merge commits: each one's
    /// short id and subject.
    pub(crate) fn commits_since(&self, commit: &str) -> Result<Vec<(String, String)>> {
        let range = format!("{commit}..HEAD");
        Ok(self
            .git(&["log", "--reverse", "--no-merges", "--format=%h %s", &range])?
            .lines()
            .filter_map(|line| line.split_once(' '))
            .map(|(id, subject)| (id.to_string(), subject.to_string()))
            .collect())
    }

    /// The short name of a commit.
    pub(crate) fn short(&self, rev: &str) -> Result<String> {
        Ok(self.git(&["rev-parse", "--short", rev])?.trim().to_string())
    }

    /// Whether every file in the worktree is committed; new files count, ignored ones do not.
    pub(crate) fn committed(&self) -> Result<bool> {
        Ok(self.git(&["status", "--porcelain"])?.trim().is_empty())
    }

    /// The id of the tree the worktree holds right now, uncommitted and new files included.
    /// Proof is named by this, not by the last commit.
    pub(crate) fn tree(&self) -> Result<String> {
        let index = PathBuf::from(
            self.git(&["rev-parse", "--path-format=absolute", "--git-path", "index"])?
                .trim(),
        );
        let tmp_dir = self.common.join("fearlezz").join("tmp");
        std::fs::create_dir_all(&tmp_dir)?;
        let tmp = tmp_dir.join(format!("index-{}", std::process::id()));
        if index.exists() {
            std::fs::copy(&index, &tmp)?;
        }
        let tmp_str = tmp.to_string_lossy().to_string();
        let env = [("GIT_INDEX_FILE", tmp_str.as_str())];
        let result = run_git(&self.root, &["add", "-A"], &env)
            .and_then(|_| run_git(&self.root, &["write-tree"], &env));
        let removed = match std::fs::remove_file(&tmp) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
        let tree = result?;
        removed?;
        Ok(tree.trim().to_string())
    }
}

impl Git {
    /// Each checked out branch and the worktree it lives in.
    pub(crate) fn worktrees(&self) -> Result<Vec<(String, Git)>> {
        let out = self.git(&["worktree", "list", "--porcelain"])?;
        let mut found = Vec::new();
        let mut path = None;
        for line in out.lines() {
            if let Some(p) = line.strip_prefix("worktree ") {
                path = Some(PathBuf::from(p));
            } else if let Some(b) = line.strip_prefix("branch refs/heads/")
                && let Some(root) = path.take()
            {
                let common = self.common.clone();
                found.push((b.to_string(), Git { root, common }));
            }
        }
        Ok(found)
    }
}

impl Git {
    /// Where this branch left the branch `base`, if this machine has it: the newest such
    /// commit among its remotes' copies (a fork has more than one), and the local branch only
    /// when no remote has it. Nobody keeps a local copy up to date for Fearlezz, so one left
    /// behind would count everybody's later work as this change's. One ahead holds commits no
    /// remote has, which are part of the change, and moving it must not move the change's base.
    /// Only branches count: `HEAD` or a commit would compare a change with itself.
    pub(crate) fn merge_base(&self, base: &str) -> Option<String> {
        Some(self.left(base)?.commit)
    }

    fn left(&self, base: &str) -> Option<Left> {
        let from = |(remote, full): (Option<String>, String)| {
            let commit = self.git(&["merge-base", "HEAD", &full]).ok()?;
            Some(Left {
                full,
                remote,
                commit: commit.trim().to_string(),
            })
        };
        let copies = self.copies(base);
        if copies.is_empty() {
            return from((None, format!("refs/heads/{base}")));
        }
        // None when no copy shares history with HEAD: the local branch in its place could be
        // the change itself.
        copies.into_iter().filter_map(from).reduce(|best, other| {
            let newer = best.commit != other.commit
                && self
                    .git(&["merge-base", "--is-ancestor", &best.commit, &other.commit])
                    .is_ok();
            if newer { other } else { best }
        })
    }

    /// The remotes' copies of `base` this machine has, as full refs, each with its remote;
    /// `base` may name the remote itself (`origin/main`).
    fn copies(&self, base: &str) -> Vec<(Option<String>, String)> {
        let remotes = self.remotes();
        // A remote's name may hold a slash, so the longest that fits is the one named.
        let named = remotes
            .iter()
            .filter(|remote| {
                base.strip_prefix(remote.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
            })
            .max_by_key(|remote| remote.len())
            .cloned();
        let mut copies: Vec<(Option<String>, String)> = remotes
            .into_iter()
            .map(|remote| {
                let full = format!("refs/remotes/{remote}/{base}");
                (Some(remote), full)
            })
            .chain([(named, format!("refs/remotes/{base}"))])
            .collect();
        let args: Vec<&str> = ["for-each-ref", "--format=%(refname)"]
            .into_iter()
            .chain(copies.iter().map(|(_, full)| full.as_str()))
            .collect();
        let here = self.git(&args).unwrap_or_default();
        copies.retain(|(_, full)| here.lines().any(|line| line == full));
        copies
    }

    /// Whether this machine has the branch `base`, of a remote or its own.
    pub(crate) fn has_branch(&self, base: &str) -> bool {
        !self.copies(base).is_empty() || self.has(&format!("refs/heads/{base}"))
    }

    fn has(&self, full: &str) -> bool {
        self.git(&["rev-parse", "--verify", "-q", full]).is_ok()
    }

    /// `origin` first, configured or not (a CI checkout has its refs), then the others.
    fn remotes(&self) -> Vec<String> {
        let listed = self.git(&["remote"]).unwrap_or_default();
        let others = listed.lines().filter(|r| *r != "origin");
        std::iter::once("origin")
            .chain(others)
            .map(String::from)
            .collect()
    }

    /// What a developer should know of the base commit: which one it is when their local `base`
    /// would give another, and that this machine has not heard of the branch for long.
    pub(crate) fn base_notes(&self, base: &str, now: jiff::Timestamp) -> Vec<String> {
        let Some(left) = self.left(base) else {
            return Vec::new();
        };
        let Some(name) = left.full.strip_prefix("refs/remotes/") else {
            return Vec::new();
        };
        let local = self
            .git(&["merge-base", "HEAD", &format!("refs/heads/{base}")])
            .ok()
            .filter(|local| local.trim() != left.commit);
        let differs = local.and_then(|_| {
            let commit = self.short(&left.commit).ok()?;
            Some(format!(
                "note: compared with {commit}, where this work left {name}; the local {base} is \
                 not the same and is not used"
            ))
        });
        differs
            .into_iter()
            .chain(self.old_base(&left, name, now))
            .collect()
    }

    /// The note that the remote's copy `name` may be old, when this machine last heard
    /// of that remote's branches at least [`OLD_BASE`] days before `now`: said, since asking the
    /// remote on every command would make each wait for the network. None when the copy itself
    /// is newer than that, or nothing here noted when it came.
    fn old_base(&self, left: &Left, name: &str, now: jiff::Timestamp) -> Option<String> {
        let remote = left.remote.as_deref()?;
        let committed = self
            .git(&["log", "-1", "--format=%ct", &left.full])
            .ok()?
            .trim()
            .parse::<i64>()
            .ok()?;
        let modified = |file: PathBuf| {
            let at = file.metadata().ok()?.modified().ok()?;
            Some(jiff::Timestamp::try_from(at).ok()?.as_second())
        };
        // Each worktree notes its last fetch, which may have been of another branch only.
        let branch = left.full.strip_prefix(&format!("refs/remotes/{remote}/"))?;
        let named = format!("branch '{branch}' of ");
        let url = self.git(&["remote", "get-url", remote]).ok();
        let heard = |text: &str| {
            text.lines()
                .filter_map(|line| line.split_once(&named))
                .any(|(_, from)| {
                    url.as_deref()
                        .is_some_and(|url| address(url) == address(from))
                })
        };
        let fetches = std::fs::read_dir(self.common.join("worktrees"))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|dir| dir.path())
            .chain([self.common.clone()])
            .map(|dir| dir.join("FETCH_HEAD"))
            .filter(|file| std::fs::read_to_string(file).is_ok_and(|text| heard(&text)));
        // The branch moved here (a fetch, a push), or the clone was made.
        let logs = self.common.join("logs/refs/remotes").join(remote);
        let known = fetches
            .chain([logs.join(branch), logs.join("HEAD")])
            .filter_map(modified)
            .max()?
            .max(committed);
        let days = (now.as_second() - known) / (24 * 3600);
        (days >= OLD_BASE).then(|| {
            format!(
                "note: {name} is as this machine knew it {days} days ago; git fetch {remote}, \
                 so the change is compared with what the branch is now"
            )
        })
    }

    /// Where this branch left the branch `base` of a remote, if one has it.
    pub(crate) fn merge_base_on_remote(&self, base: &str) -> Option<String> {
        let left = self.left(base).filter(|left| left.remote.is_some())?;
        Some(left.commit)
    }

    /// A checkout of `commit` shared by every journal, and a hold on it: while the returned
    /// file lives, no other command removes it. Keeps the three most recently used and
    /// removes older ones nobody holds. `name` tells apart checkouts of one commit, such as
    /// one with a change's test files laid over it. They live in [`Git::bases_dir`].
    pub(crate) fn base_worktree(&self, commit: &str, name: &str) -> Result<(Git, Lease)> {
        let bases = self.bases_dir()?;
        let dir = bases.join("checkouts");
        std::fs::create_dir_all(&dir)?;
        let repo = bases.join("repo");
        if !repo.exists() {
            std::fs::write(&repo, self.common.to_string_lossy().as_bytes())?;
        }
        // One command at a time adds or prunes bases, so two never add the same one and none
        // prunes a base another just took.
        let _lock = Lease::take(&bases.join("lock"), Mode::Only)?;
        self.drop_bases_in_git_folder();
        let id = &format!("{}{name}", commit.get(..12).unwrap_or(commit));
        let hold = Lease::take(&bases.join("holds").join(id), Mode::Shared)?;
        let root = dir.join(id);
        if !root.exists() {
            let path = root.to_string_lossy().to_string();
            // Forced: git may still list the folder after the cache was cleared.
            self.git(&["worktree", "add", "--detach", "--force", &path, commit])?;
        }
        // Touch it so pruning keeps the bases in use.
        let now = std::time::SystemTime::now();
        std::fs::File::open(&root)?.set_modified(now)?;
        let mut used = checkouts(&dir);
        used.sort_by_key(|b| std::cmp::Reverse(b.0));
        for (_, old) in used.into_iter().skip(3) {
            self.remove_base(&bases, &old)?;
        }
        Ok((
            Git {
                root: root.canonicalize()?,
                common: self.common.clone(),
            },
            hold,
        ))
    }

    /// Where this repository keeps its base checkouts: in the per user cache, outside the
    /// repository, since tools refuse or skip files below `.git` (Vite's dev server answers
    /// 403 there). One folder per repository, told apart by its shared git folder, which a
    /// `repo` file in it names so pruning can tell when the repository is gone.
    pub(crate) fn bases_dir(&self) -> Result<PathBuf> {
        let main = match self.common.file_name() {
            Some(n) if n == ".git" => self.common.parent().unwrap_or(&self.common),
            _ => &self.common,
        };
        let label: String = main
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let hash = crate::files::sha256_hex(self.common.to_string_lossy().as_bytes());
        Ok(crate::files::UserDir::Cache
            .path()?
            .join("bases")
            .join(format!("{label}-{}", hash.get(..12).unwrap_or(&hash))))
    }

    /// Removes one base checkout unless another command holds it; then it goes on a later run.
    fn remove_base(&self, bases: &Path, checkout: &Path) -> Result<()> {
        let Some(name) = checkout.file_name() else {
            return Ok(());
        };
        let Some(_free) = Lease::try_take(&bases.join("holds").join(name), Mode::Only)? else {
            return Ok(());
        };
        let path = checkout.to_string_lossy().to_string();
        if let Err(e) = self.git(&["worktree", "remove", "--force", &path]) {
            eprintln!("could not remove the old base {path}: {e:#}");
        }
        Ok(())
    }

    /// Earlier versions kept base checkouts below `.git/fearlezz/base`; they go once.
    fn drop_bases_in_git_folder(&self) {
        let fearlezz = self.common.join("fearlezz");
        let old = fearlezz.join("base");
        let Ok(entries) = std::fs::read_dir(&old) else {
            return;
        };
        for entry in entries.filter_map(std::result::Result::ok) {
            let path = entry.path().to_string_lossy().to_string();
            if let Err(e) = self.git(&["worktree", "remove", "--force", &path]) {
                eprintln!("could not remove the old base {path}: {e:#}");
            }
        }
        for gone in [old, fearlezz.join("base-holds")] {
            if let Err(e) = std::fs::remove_dir_all(&gone)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                eprintln!("could not remove {}: {e}", gone.display());
            }
        }
        if let Err(e) = std::fs::remove_file(fearlezz.join("base.lock"))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            eprintln!("could not remove the old base lock: {e}");
        }
    }

    /// Cleans the base cache at most once a day: this repository's checkouts unused for
    /// `keep_days` (unless held), git's records of checkouts whose folder is gone, and the
    /// folders of repositories that no longer exist.
    pub(crate) fn prune_bases(&self, keep_days: i64) -> Result<()> {
        let bases = self.bases_dir()?;
        let marker = bases.join("pruned");
        let day = std::time::Duration::from_hours(24);
        let now = std::time::SystemTime::now();
        let age = |path: &Path| {
            let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
            now.duration_since(modified).ok()
        };
        if !bases.exists() || age(&marker).is_some_and(|d| d < day) {
            return Ok(());
        }
        let _lock = Lease::take(&bases.join("lock"), Mode::Only)?;
        let keep = day * u32::try_from(keep_days).unwrap_or(u32::MAX);
        for (_, checkout) in checkouts(&bases.join("checkouts")) {
            if age(&checkout).is_some_and(|d| d > keep) {
                self.remove_base(&bases, &checkout)?;
            }
        }
        self.git(&["worktree", "prune"])?;
        if let Some(all) = bases.parent() {
            for other in std::fs::read_dir(all)?.filter_map(std::result::Result::ok) {
                let gone = std::fs::read_to_string(other.path().join("repo"))
                    .is_ok_and(|common| !Path::new(common.trim()).exists());
                if gone && let Err(e) = std::fs::remove_dir_all(other.path()) {
                    eprintln!("could not remove {}: {e}", other.path().display());
                }
            }
        }
        std::fs::write(&marker, b"")?;
        Ok(())
    }
}

/// `owner/name` of a GitHub remote URL: `https://github.com/o/r(.git)`, `git@github.com:o/r`
/// or `ssh://git@github.com/o/r`.
fn github_slug(url: &str) -> Option<String> {
    let rest = [
        "https://github.com/",
        "http://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .iter()
    .find_map(|prefix| url.strip_prefix(prefix))?;
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, name) = rest.split_once('/')?;
    (!owner.is_empty() && !name.is_empty() && !name.contains('/'))
        .then(|| format!("{owner}/{name}"))
}

/// Each checkout in `dir`, with when it was last used.
fn checkouts(dir: &Path) -> Vec<(std::time::SystemTime, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(std::result::Result::ok)
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect()
}

fn run_git(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Result<String> {
    let mut cmd = Command::new("git");
    cmd.args(args).current_dir(dir).envs(env.iter().copied());
    Ok(String::from_utf8(crate::process::read(&mut cmd, None)?)?)
}
