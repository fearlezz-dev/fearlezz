//! The local journal: one signal per line, appended by hooks and sent by `sync`, with each
//! session's count, what the host has accepted and the locks that keep them straight.
//!
//! In the companion's state folder:
//! - `journal.jsonl`: each signal as one JSON line, exactly as it is sent.
//! - `sent`: how many bytes of the journal the host has accepted.
//! - `sessions/<agent>-<id>`: a session's last `n`, and its last kind and when, for heartbeats.
//! - `journal.lock`: held to number a signal and append it, and to trim the journal.
//! - `sync.lock`: held by the one `sync` of the machine.
//! - `refused`: the stamp of a sign in the host refused, so hooks start no sync until it changes.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use fearlezz_track::{Kind, Place, SessionKey, Signal};
use serde::{Deserialize, Serialize};

const JOURNAL: &str = "journal.jsonl";
const SENT: &str = "sent";
const SESSIONS: &str = "sessions";
const LOCK: &str = "journal.lock";
const SYNC_LOCK: &str = "sync.lock";
const REFUSED: &str = "refused";

/// How often a session that keeps working or keeps asking the same says so again.
const HEARTBEAT_MS: i64 = 60 * 1000;

/// How long a sent signal stays in the journal, for `show`.
const KEEP_SENT_MS: i64 = 7 * 24 * 60 * 60 * 1000;

/// How long a session's count is kept after its last signal. A session resumed after that
/// counts from 1 again, which the host would take for signals it already has.
const KEEP_COUNT: Duration = Duration::from_hours(90 * 24);

/// How long a hook waits for the journal before it drops its signal.
const LOCK_WAIT: Duration = Duration::from_secs(2);

/// A session's count: its last `n`, and its last kind (as JSON, so a kind a newer companion
/// wrote never makes it unreadable) and when.
#[derive(Default, Serialize, Deserialize)]
struct Count {
    n: u64,
    #[serde(default)]
    last: Option<serde_json::Value>,
    #[serde(default)]
    at: i64,
}

/// Numbers the moment `kind` of `session` and appends it to the journal in `state`, placed by
/// `place`, unless it repeats a working moment of the last minute, or is an ask that says only
/// what it asked (a notification of a prompt) within a minute of an ask; its `n` when it did.
pub(crate) fn append(
    state: &Path,
    session: SessionKey,
    kind: Kind,
    parent: Option<SessionKey>,
    place: impl FnOnce() -> Option<Place>,
) -> io::Result<Option<u64>> {
    let counts = state.join(SESSIONS);
    fs::create_dir_all(&counts)?;
    let file = counts.join(count_name(&session)?);
    let _lock = lock(state, LOCK_WAIT)?;
    let mut count = match fs::read(&file) {
        Ok(bytes) => serde_json::from_slice(&bytes).ok(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Count::default()),
        Err(_) => None,
    }
    // A count that cannot be read must never start again at 1: the host would take every
    // later signal for one it has.
    .map_or_else(|| recovered(state, &session), Ok)?;
    let at = now_ms();
    let this = serde_json::to_value(&kind)?;
    let last_kind = count
        .last
        .as_ref()
        .and_then(|l| l.get("kind"))
        .and_then(serde_json::Value::as_str);
    let repeats = match &kind {
        Kind::Working => count.last.as_ref() == Some(&this),
        // A prompt's notification after the ask its hook already told, or the same again.
        Kind::Asked { ask: None, .. } => last_kind == Some("asked"),
        Kind::Started
        | Kind::Prompted
        | Kind::Asked { .. }
        | Kind::Answered { .. }
        | Kind::Stopped { .. }
        | Kind::Ended
        | Kind::Reported { .. }
        | Kind::Titled { .. }
        | Kind::Attached { .. }
        | Kind::Linked { .. }
        | Kind::FullSendRequested { .. } => false,
    } && at - count.at < HEARTBEAT_MS;
    if repeats {
        return Ok(None);
    }
    count.n += 1;
    count.last = Some(this);
    count.at = at;
    // The count first: a signal that then fails to append leaves a gap, never a reused n.
    write_whole(&file, &serde_json::to_vec(&count)?)?;
    let signal = Signal {
        session,
        n: count.n,
        at,
        kind,
        place: place(),
        parent,
    };
    let mut line = serde_json::to_vec(&signal)?;
    line.push(b'\n');
    let mut journal = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(state.join(JOURNAL))?;
    // A line a full disk cut short would swallow this one: end it first.
    if !ends_a_line(&mut journal)? {
        line.insert(0, b'\n');
    }
    journal.write_all(&line)?;
    Ok(Some(count.n))
}

/// Runs `f` holding the journal's lock, waited for at most two seconds.
pub(crate) fn locked<T>(state: &Path, f: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    fs::create_dir_all(state)?;
    let _lock = lock(state, LOCK_WAIT)?;
    f()
}

/// Whether `journal` is empty or ends with a newline.
fn ends_a_line(journal: &mut File) -> io::Result<bool> {
    let len = journal.metadata()?.len();
    if len == 0 {
        return Ok(true);
    }
    let mut last = [0];
    journal.seek(SeekFrom::Start(len - 1))?;
    journal.read_exact(&mut last)?;
    Ok(last == *b"\n")
}

/// The count of `session` from the journal, for when its file cannot be read.
fn recovered(state: &Path, session: &SessionKey) -> io::Result<Count> {
    let bytes = read_journal(state)?;
    let n = bytes
        .split(|b| *b == b'\n')
        .filter_map(|l| serde_json::from_slice::<Signal>(l).ok())
        .filter(|s| s.session == *session)
        .map(|s| s.n)
        .max()
        .unwrap_or(0);
    Ok(Count {
        n,
        last: None,
        at: 0,
    })
}

/// The file of a session's count: the agent and its id, with anything but letters, digits,
/// `-` and `_` escaped, so an id never names another folder.
pub(crate) fn count_name(session: &SessionKey) -> io::Result<String> {
    let agent = serde_json::to_value(session.agent)?;
    let mut name = format!("{}-", agent.as_str().unwrap_or("other"));
    for byte in session.id.bytes() {
        if byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' {
            name.push(char::from(byte));
        } else {
            name.push('%');
            for digit in [byte >> 4, byte & 0xf] {
                name.push(char::from_digit(u32::from(digit), 16).unwrap_or('0'));
            }
        }
    }
    if name.len() > 200 {
        return Err(io::Error::other("session id too long"));
    }
    Ok(name)
}

/// The journal's lock, waiting at most `wait` for another holder.
fn lock(state: &Path, wait: Duration) -> io::Result<File> {
    let file = open_lock(&state.join(LOCK))?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if start.elapsed() < wait => {
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(TryLockError::WouldBlock) => return Err(io::Error::other("journal is locked")),
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
}

fn open_lock(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
}

/// The machine's one sync, held until dropped; None when another holds it.
pub(crate) fn hold_sync(state: &Path) -> io::Result<Option<File>> {
    fs::create_dir_all(state)?;
    let file = open_lock(&state.join(SYNC_LOCK))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// Notes that the host refused the sign in stamped `stamp` (see `dirs::login_stamp`), or with
/// None that it took it.
pub(crate) fn note_refused(state: &Path, stamp: Option<&str>) -> io::Result<()> {
    match stamp {
        Some(stamp) => write_whole(&state.join(REFUSED), stamp.as_bytes()),
        None => match fs::remove_file(state.join(REFUSED)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// Whether the host refused the sign in stamped `stamp`: then nothing is sent until it changes.
pub(crate) fn refused(state: &Path, stamp: &str) -> bool {
    fs::read_to_string(state.join(REFUSED)).is_ok_and(|s| s == stamp)
}

/// Whether a sync runs now, or this cannot tell.
pub(crate) fn syncing(state: &Path) -> bool {
    !matches!(hold_sync(state), Ok(Some(_)))
}

/// Signals of the journal the host has not accepted, oldest first, and where in the journal
/// they end.
pub(crate) struct Unsent {
    pub signals: Vec<Signal>,
    pub start: u64,
    pub end: u64,
}

/// At most `max` of the signals after what the host accepted. A line that is not a signal is
/// passed over; a line still being written is left for later.
pub(crate) fn unsent(state: &Path, max: usize) -> io::Result<Unsent> {
    let bytes = read_journal(state)?;
    let start = sent(state, &bytes);
    let mut signals = Vec::new();
    let mut end = start;
    for line in bytes
        .get(start..)
        .unwrap_or_default()
        .split_inclusive(|b| *b == b'\n')
    {
        if signals.len() >= max || !line.ends_with(b"\n") {
            break;
        }
        end += line.len();
        if let Ok(signal) = serde_json::from_slice::<Signal>(line) {
            signals.push(signal);
        }
    }
    Ok(Unsent {
        signals,
        start: start as u64,
        end: end as u64,
    })
}

/// Notes that the host accepted the journal up to `end`.
pub(crate) fn mark_sent(state: &Path, end: u64) -> io::Result<()> {
    write_whole(&state.join(SENT), end.to_string().as_bytes())
}

/// Every signal of the journal, and how many of them the host accepted.
pub(crate) fn all(state: &Path) -> io::Result<(Vec<Signal>, usize)> {
    let bytes = read_journal(state)?;
    let start = sent(state, &bytes);
    let parse = |part: &[u8]| -> Vec<Signal> {
        part.split(|b| *b == b'\n')
            .filter_map(|l| serde_json::from_slice(l).ok())
            .collect()
    };
    let mut signals = parse(bytes.get(..start).unwrap_or_default());
    let accepted = signals.len();
    signals.extend(parse(bytes.get(start..).unwrap_or_default()));
    Ok((signals, accepted))
}

/// Drops sent signals older than a week from the journal, and counts of sessions silent for
/// months.
pub(crate) fn trim(state: &Path) -> io::Result<()> {
    let _lock = lock(state, Duration::from_secs(10))?;
    let bytes = read_journal(state)?;
    let start = sent(state, &bytes);
    let oldest = now_ms() - KEEP_SENT_MS;
    let (done, rest) = bytes.split_at(start.min(bytes.len()));
    let mut kept = Vec::with_capacity(bytes.len());
    for line in done.split_inclusive(|b| *b == b'\n') {
        let young = serde_json::from_slice::<Signal>(line).is_ok_and(|s| s.at >= oldest);
        if young {
            kept.extend_from_slice(line);
        }
    }
    if kept.len() < done.len() {
        // What was sent first, smaller: a crash before the journal is replaced only sends
        // signals again, which the host keeps once.
        mark_sent(state, kept.len() as u64)?;
        kept.extend_from_slice(rest);
        write_whole(&state.join(JOURNAL), &kept)?;
    }
    forget_old_counts(&state.join(SESSIONS));
    Ok(())
}

fn forget_old_counts(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > KEEP_COUNT));
        if old {
            drop(fs::remove_file(entry.path()));
        }
    }
}

fn read_journal(state: &Path) -> io::Result<Vec<u8>> {
    match fs::read(state.join(JOURNAL)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        read => read,
    }
}

/// Where what the host accepted ends in `journal`: at a line's start, never past its end.
fn sent(state: &Path, journal: &[u8]) -> usize {
    let at: usize = fs::read_to_string(state.join(SENT))
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    if at == 0 || at > journal.len() {
        return 0;
    }
    if journal.get(at - 1) == Some(&b'\n') {
        return at;
    }
    // Inside a line: the journal was trimmed and the crash came before it was replaced. The
    // next line start is still at most what was sent.
    journal
        .get(at..)
        .and_then(|rest| rest.iter().position(|b| *b == b'\n'))
        .map_or(journal.len(), |i| at + i + 1)
}

/// Writes `path` whole through a file beside it, so a reader never sees half of it.
pub(crate) fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = PathBuf::from(path);
    tmp.as_mut_os_string()
        .push(format!(".{}.tmp", std::process::id()));
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        drop(fs::remove_file(&tmp));
    })
}

/// Milliseconds since the epoch.
pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}
