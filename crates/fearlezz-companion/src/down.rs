//! What the person's space said back (`fearlezz_track::Down`), kept beside the journal where
//! hooks read it: `sync` writes it as it comes down the socket, and a hook reads it without
//! touching the network.
//!
//! In the companion's state folder, below `down/`, each file named by its session as the
//! journal's counts are (`journal::count_name`):
//! - `answers/<session>-<n>.json`: the host's answer to the ask that is signal `n`.
//! - `full-send/<session>`: there while the session is marked full send.
//! - `status/<session>.json`: an open request for the session's status, and whether the agent
//!   was told (`Status`).
//! - `waiting/<session>-<n>`: locked by a hook while it waits on ask `n`, so `sync` holds its
//!   socket while any does.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use fearlezz_track::{Delivered, Down, SessionKey};
use serde::{Deserialize, Serialize};

use crate::journal;

const DOWN: &str = "down";
const ANSWERS: &str = "answers";
const FULL_SEND: &str = "full-send";
const STATUS: &str = "status";
const WAITING: &str = "waiting";

/// How recently a session must have said something for its full send mark or its status
/// request to keep `sync` up: a session quiet this long is not at work.
const ACTIVE: Duration = Duration::from_mins(30);

/// How long an answer is kept for a hook that waits on it.
const KEEP_ANSWER: Duration = Duration::from_hours(24);

fn dir(state: &Path, part: &str) -> PathBuf {
    state.join(DOWN).join(part)
}

fn file(state: &Path, part: &str, session: &SessionKey, suffix: &str) -> io::Result<PathBuf> {
    let name = journal::count_name(session)?;
    Ok(dir(state, part).join(format!("{name}{suffix}")))
}

fn answer_file(state: &Path, session: &SessionKey, n: u64) -> io::Result<PathBuf> {
    file(state, ANSWERS, session, &format!("-{n}.json"))
}

/// Keeps what `down` says.
pub(crate) fn apply(state: &Path, down: &Down) -> io::Result<()> {
    match down {
        Down::Now {
            full_send,
            answers,
            status,
        } => {
            let marks = dir(state, FULL_SEND);
            fs::create_dir_all(&marks)?;
            let wanted: Vec<String> = full_send
                .iter()
                .filter_map(|s| journal::count_name(s).ok())
                .collect();
            for entry in fs::read_dir(&marks)?.flatten() {
                if !wanted
                    .iter()
                    .any(|w| *w == *entry.file_name().to_string_lossy())
                {
                    drop(fs::remove_file(entry.path()));
                }
            }
            for session in full_send {
                mark(state, session, true)?;
            }
            for answer in answers {
                keep_answer(state, answer)?;
            }
            let asked = dir(state, STATUS);
            fs::create_dir_all(&asked)?;
            let wanted: Vec<String> = status
                .iter()
                .filter_map(|s| journal::count_name(&s.session).ok())
                .map(|name| format!("{name}.json"))
                .collect();
            for entry in fs::read_dir(&asked)?.flatten() {
                if !wanted
                    .iter()
                    .any(|w| *w == *entry.file_name().to_string_lossy())
                {
                    drop(fs::remove_file(entry.path()));
                }
            }
            for ask in status {
                request_status(state, &ask.session, ask.at)?;
            }
            Ok(())
        }
        Down::Answered(answer) => keep_answer(state, answer),
        Down::FullSend { session, on } => mark(state, session, *on),
        Down::StatusAsked(ask) => request_status(state, &ask.session, ask.at),
        Down::Other => Ok(()),
    }
}

fn keep_answer(state: &Path, answer: &Delivered) -> io::Result<()> {
    let path = answer_file(state, &answer.session, answer.n)?;
    fs::create_dir_all(dir(state, ANSWERS))?;
    journal::write_whole(&path, &serde_json::to_vec(answer)?)
}

fn mark(state: &Path, session: &SessionKey, on: bool) -> io::Result<()> {
    let path = file(state, FULL_SEND, session, "")?;
    if on {
        fs::create_dir_all(dir(state, FULL_SEND))?;
        journal::write_whole(&path, b"")
    } else {
        match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// Drops every full send mark: a mark holds only while a socket the space told it on is open,
/// since the person may turn it off while none is.
pub(crate) fn forget_marks(state: &Path) {
    drop(fs::remove_dir_all(dir(state, FULL_SEND)));
}

/// The host's answer to ask `n` of `session`, when it gave one.
pub(crate) fn answer(state: &Path, session: &SessionKey, n: u64) -> Option<Delivered> {
    let bytes = fs::read(answer_file(state, session, n).ok()?).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Whether `session` is marked full send.
pub(crate) fn full_send(state: &Path, session: &SessionKey) -> bool {
    file(state, FULL_SEND, session, "").is_ok_and(|p| p.exists())
}

/// An open request for a session's status, as the companion keeps it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Status {
    /// When the person asked, in milliseconds since the epoch.
    pub at: i64,
    /// Whether the agent was told, and how long its transcript was then: its `STATUS:` line
    /// comes after.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub told: Option<Told>,
}

/// When the agent was told of a status request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Told {
    /// How long its transcript was, when the hook had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<u64>,
}

/// Keeps a status request for `session` made `at`, unless one is open.
fn request_status(state: &Path, session: &SessionKey, at: i64) -> io::Result<()> {
    let path = file(state, STATUS, session, ".json")?;
    if path.exists() {
        return Ok(());
    }
    fs::create_dir_all(dir(state, STATUS))?;
    let status = Status { at, told: None };
    journal::write_whole(&path, &serde_json::to_vec(&status)?)
}

/// The open status request of `session`, if any.
pub(crate) fn status(state: &Path, session: &SessionKey) -> Option<Status> {
    let bytes = fs::read(file(state, STATUS, session, ".json").ok()?).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Keeps `status` as the open request of `session`.
pub(crate) fn set_status(state: &Path, session: &SessionKey, status: &Status) -> io::Result<()> {
    let path = file(state, STATUS, session, ".json")?;
    journal::write_whole(&path, &serde_json::to_vec(status)?)
}

/// Ends the status request of `session`: it reported, or its turn ended.
pub(crate) fn clear_status(state: &Path, session: &SessionKey) {
    if let Ok(path) = file(state, STATUS, session, ".json") {
        drop(fs::remove_file(path));
    }
}

/// Held while a hook waits on ask `n` of `session`; dropping it lets `sync` end.
pub(crate) fn hold_wait(state: &Path, session: &SessionKey, n: u64) -> io::Result<File> {
    fs::create_dir_all(dir(state, WAITING))?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(file(state, WAITING, session, &format!("-{n}"))?)?;
    file.lock_shared()?;
    Ok(file)
}

/// Whether `sync` must hold its socket: a hook waits on an ask, or a session at work in the
/// last half hour is marked full send or has a status request open.
pub(crate) fn needed(state: &Path) -> bool {
    let waiting = fs::read_dir(dir(state, WAITING))
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| held(&entry.path()));
    waiting || active_in(state, FULL_SEND, "") || active_in(state, STATUS, ".json")
}

/// Whether a hook holds the lock of `path`.
fn held(path: &Path) -> bool {
    let Ok(file) = OpenOptions::new().write(true).open(path) else {
        return false;
    };
    matches!(file.try_lock(), Err(TryLockError::WouldBlock))
}

/// Whether a file of `part` names a session that said something in the last half hour.
fn active_in(state: &Path, part: &str, suffix: &str) -> bool {
    let Ok(counts) = fs::read_dir(state.join("sessions")) else {
        return false;
    };
    let names: Vec<String> = fs::read_dir(dir(state, part))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_suffix(suffix)
                .map(str::to_owned)
        })
        .collect();
    if names.is_empty() {
        return false;
    }
    counts.flatten().any(|count| {
        names
            .iter()
            .any(|n| *n == *count.file_name().to_string_lossy())
            && count
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|age| age < ACTIVE))
    })
}

/// Drops answers older than a day and the files of waits no hook holds.
pub(crate) fn trim(state: &Path) {
    for entry in fs::read_dir(dir(state, ANSWERS))
        .into_iter()
        .flatten()
        .flatten()
    {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > KEEP_ANSWER));
        if old {
            drop(fs::remove_file(entry.path()));
        }
    }
    for entry in fs::read_dir(dir(state, WAITING))
        .into_iter()
        .flatten()
        .flatten()
    {
        if !held(&entry.path()) {
            drop(fs::remove_file(entry.path()));
        }
    }
}
