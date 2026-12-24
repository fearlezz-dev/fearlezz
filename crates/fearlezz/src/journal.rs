//! A journal: the append-only record of one piece of work, one per branch. Everything shown
//! about the work (stage, what is stale, what is next) is derived from it.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use fearlezz_proof::asked::Link;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::question::{Pointed, Shown};
use crate::store::Outcome;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub at: Timestamp,
    #[serde(flatten)]
    pub event: Event,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Event {
    Ran {
        check: String,
        key: String,
        result: String,
        outcome: Outcome,
        tree: String,
        reused: bool,
    },
    Stage {
        to: String,
        reason: Option<String>,
    },
    Wait {
        question: String,
        /// What the developer looks at to answer it, if anything.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shown: Option<Shown>,
    },
    /// The developer pointed at something in what the question with this id shows.
    Pointed {
        question: String,
        note: Pointed,
    },
    /// The agent read the notes with these ids.
    Read {
        notes: Vec<String>,
    },
    /// The developer said yes to the question with this id.
    Yes {
        question: String,
        /// How many browsers the gate had let in by then.
        browsers: usize,
    },
    Note {
        text: String,
    },
    /// The agent said what was asked: what it is for, and what should change.
    Asked {
        purpose: String,
        parts: Vec<String>,
    },
    /// Another part of what was asked, with what should show it.
    PartAdded {
        text: String,
        by: Vec<Link>,
    },
    /// The part numbered `part`, from 1, got other words, other links (which replace the ones
    /// it had) or was dropped for a reason; what is none stayed as it was.
    PartChanged {
        part: usize,
        text: Option<String>,
        by: Option<Vec<Link>>,
        dropped: Option<String>,
    },
    /// An event of a feature since removed (the kind, goal and claims of the work, approvals
    /// of pictures), kept readable so older journals still load.
    #[serde(other)]
    Retired,
}

pub(crate) struct Journal {
    pub name: String,
    /// Where events are appended; `None` keeps them in memory only.
    file: Option<PathBuf>,
    pub entries: Vec<Entry>,
    /// Partial histories are useful for display but cannot justify deletion.
    pub incomplete: bool,
}

fn journals_dir(common: &Path) -> PathBuf {
    common.join("fearlezz").join("journals")
}

/// Branch names hold `/`; folder names cannot.
fn folder(name: &str) -> String {
    name.replace('%', "%25").replace('/', "%2F")
}

fn unfolder(folder: &str) -> String {
    folder.replace("%2F", "/").replace("%25", "%")
}

impl Journal {
    /// Reads a journal. A line this version cannot read (written by a newer Fearlezz in
    /// another worktree, or cut short by a crash) is skipped with a warning, so one bad line
    /// never hides every other journal.
    pub(crate) fn open(common: &Path, name: &str) -> Result<Journal> {
        let file = journals_dir(common).join(folder(name)).join("events.jsonl");
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e).with_context(|| format!("reading {}", file.display())),
        };
        let mut entries = Vec::new();
        let mut skipped = 0;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            match serde_json::from_str(line) {
                Ok(entry) => entries.push(entry),
                Err(_) => skipped += 1,
            }
        }
        if skipped > 0 {
            eprintln!(
                "warning: skipped {skipped} unreadable entries in journal {name} ({}); a newer \
                 Fearlezz may have written them",
                file.display()
            );
        }
        Ok(Journal {
            name: name.to_string(),
            file: Some(file),
            entries,
            incomplete: skipped > 0,
        })
    }

    /// A journal that lives only as long as this command: for proving a commit, which says
    /// nothing about any piece of work.
    pub(crate) fn in_memory(name: &str) -> Journal {
        Journal {
            name: name.to_string(),
            file: None,
            entries: Vec::new(),
            incomplete: false,
        }
    }

    pub(crate) fn all(common: &Path) -> Result<Vec<Journal>> {
        let dirs = match fs::read_dir(journals_dir(common)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            other => other?,
        };
        let mut journals = Vec::new();
        for dir in dirs {
            let dir = dir?;
            let name = unfolder(&dir.file_name().to_string_lossy());
            let journal = Journal::open(common, &name)?;
            if journal.incomplete || !journal.entries.is_empty() {
                journals.push(journal);
            }
        }
        Ok(journals)
    }

    /// The folder this journal is kept in, unless it lives in memory only.
    pub(crate) fn dir(&self) -> Option<&Path> {
        self.file.as_deref()?.parent()
    }

    pub(crate) fn append(&mut self, at: Timestamp, event: Event) -> Result<()> {
        let entry = Entry { at, event };
        if let Some(file) = &self.file {
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir)?;
            }
            let mut line = serde_json::to_string(&entry)?;
            line.push('\n');
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(file)?
                .write_all(line.as_bytes())?;
        }
        self.entries.push(entry);
        Ok(())
    }
}
