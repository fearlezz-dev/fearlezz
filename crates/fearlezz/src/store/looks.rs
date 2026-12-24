//! A look can outlive either run. Reclaim it only when every file still has another
//! copy in a result this cleanup keeps. No paths from a manifest are used for deletion.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context as _, Result, ensure};

use super::{AgainstBase, Looked, RunResult};
use crate::look;

#[derive(Default)]
pub(super) struct Retained {
    referenced: BTreeSet<PathBuf>,
    copies: HashMap<String, Vec<PathBuf>>,
}

impl Retained {
    /// Read every base, including those of unfinished runs. A reference whose result
    /// expires today gets one more cleanup cycle. On uncertainty do not sweep looks.
    pub(super) fn references(&mut self, run: &Path) -> Result<()> {
        let dir = run.join("against");
        match dir.symlink_metadata() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            metadata => ensure!(metadata?.is_dir(), "invalid against folder"),
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            ensure!(
                entry.metadata()?.is_file() && path.extension().is_some_and(|ext| ext == "json"),
                "unexpected base record {}",
                path.display()
            );
            let record: AgainstBase = serde_json::from_slice(&fs::read(&path)?)
                .with_context(|| format!("reading {}", path.display()))?;
            ensure!(
                record.look.is_some() || record.red.is_some(),
                "empty base record"
            );
            if let Some(Looked::At(dir)) = record.look {
                ensure!(dir.is_absolute(), "invalid comparison path");
                // Resolve aliases on case insensitive volumes as well.
                if dir.try_exists()? {
                    self.referenced.insert(dir.canonicalize()?);
                }
            }
        }
        Ok(())
    }

    pub(super) fn media(&mut self, run: &RunResult) {
        for proof in look::media_proofs(run) {
            let file = run.dir.join(&proof.file);
            // A link out of the store, even in a parent folder, is no second copy.
            if file.starts_with(&run.dir)
                && file.canonicalize().is_ok_and(|real| real == file)
                && file.is_file()
            {
                self.copies.entry(proof.filename()).or_default().push(file);
            }
        }
    }

    pub(super) fn prune(self, root: &Path, since: SystemTime) -> Result<()> {
        if self.copies.is_empty() || !root.try_exists()? || !root.symlink_metadata()?.is_dir() {
            return Ok(());
        }
        let root = &root.canonicalize()?;
        let mut todo = vec![root.to_owned()];
        while let Some(parent) = todo.pop() {
            for entry in fs::read_dir(parent)? {
                let entry = entry?;
                if !entry.file_type()?.is_dir() {
                    continue;
                }
                let dir = entry.path();
                if !dir.join("look.json").try_exists()? {
                    // Checks expanded per project have slashes in their names.
                    todo.push(dir);
                } else if !self.referenced.contains(&dir) && self.disposable(root, &dir, since)? {
                    // Move the entire comparison out of view first, just as a build
                    // moves it into view. Readers never see a partially removed look.
                    let trash = tempfile::tempdir_in(root)?;
                    fs::rename(&dir, trash.path().join("old"))?;
                    trash.close()?;
                }
            }
        }
        Ok(())
    }

    fn disposable(&self, root: &Path, dir: &Path, since: SystemTime) -> Result<bool> {
        let manifest = dir.join("look.json");
        let media = dir.join("media");
        if dir.metadata()?.modified()? >= since
            || !manifest.symlink_metadata()?.is_file()
            || manifest.metadata()?.modified()? >= since
            || fs::read_dir(dir)?.count() != 2
        {
            return Ok(false);
        }
        let Some(look) = look::saved(dir) else {
            return Ok(false);
        };
        let Some((check, tag)) = dir
            .strip_prefix(root)?
            .to_str()
            .and_then(|s| s.rsplit_once('-'))
        else {
            return Ok(false);
        };
        if check != look.check
            || tag.len() != 10
            || !tag.bytes().all(|b| b.is_ascii_hexdigit())
            || media.metadata()?.modified()? >= since
        {
            return Ok(false);
        }
        let mut expected = BTreeSet::new();
        for item in &look.items {
            for rel in [&item.before, &item.after, &item.webp]
                .into_iter()
                .flatten()
            {
                expected.insert(dir.join(rel));
            }
        }
        for entry in fs::read_dir(media)? {
            let entry = entry?;
            let file = entry.path();
            let metadata = entry.metadata()?;
            if !expected.remove(&file)
                || !metadata.is_file()
                || metadata.modified()? >= since
                || !self.duplicated(&file)
            {
                return Ok(false);
            }
        }
        Ok(expected.is_empty())
    }

    fn duplicated(&self, file: &Path) -> bool {
        let Some((side, name)) = file
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(|s| s.split_once('-'))
        else {
            return false;
        };
        matches!(side, "before" | "after")
            && self.copies.get(name).is_some_and(|copies| {
                copies
                    .iter()
                    .any(|other| equal(file, other).unwrap_or(false))
            })
    }
}

/// Names and sizes only narrow the search. Compare the bytes in bounded memory,
/// including films too large to hold at once.
fn equal(a: &Path, b: &Path) -> io::Result<bool> {
    let mut a = fs::File::open(a)?;
    let mut b = fs::File::open(b)?;
    let len = a.metadata()?.len();
    if len != b.metadata()?.len() {
        return Ok(false);
    }
    let mut left = vec![0; 65536];
    let mut right = vec![0; 65536];
    loop {
        let n = a.read(&mut left)?;
        if n == 0 {
            return Ok(b.read(&mut right)? == 0);
        }
        right.resize(n, 0);
        b.read_exact(&mut right)?;
        if !left.starts_with(&right) {
            return Ok(false);
        }
    }
}
