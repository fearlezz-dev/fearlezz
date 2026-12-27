//! Where the worker keeps its database and files while the tests run: in memory where the
//! machine has room, for the worker syncs its database on every commit, on the thread that serves
//! its requests, and on a disk other work keeps busy it stands still for as long as a sync takes.
//! The state only has to outlive its run, so it loses nothing by never reaching a disk.

use std::fs::File;
use std::io;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

/// Memory as a folder, on Linux.
const MEMORY: &str = "/dev/shm";
/// The room asked of it, in bytes: a run leaves about 100 MB, and a container may give it only 64.
const ROOM: u64 = 1024 * 1024 * 1024;
/// How every state folder's name starts.
const NAME: &str = "fearlezz-host-tests-";
/// The file in a state folder in memory its run holds locked for as long as it lives. It gets
/// this name only once it is locked, so one found unlocked is of a run that ended.
const LOCK: &str = "lock";

/// The folder of one run's state, which only its user may open.
pub(crate) struct State {
    pub(crate) folder: TempDir,
    /// Why the state is on disk, when it is.
    pub(crate) on_disk: Option<String>,
    /// Says to other runs that this one lives.
    #[allow(dead_code, reason = "held, never read")]
    lock: Option<File>,
}

impl State {
    pub(crate) fn new() -> State {
        State::in_memory_or_on_disk(Path::new(MEMORY), ROOM)
    }

    /// In `memory` when that is memory with `room` bytes free that this user may write to, and
    /// otherwise on disk, whatever is wrong with it.
    fn in_memory_or_on_disk(memory: &Path, room: u64) -> State {
        let on_disk = match in_memory(memory, room) {
            Ok((folder, lock)) => {
                return State {
                    folder,
                    on_disk: None,
                    lock: Some(lock),
                };
            }
            Err(why) => format!("{}: {why}", memory.display()),
        };
        State {
            folder: named().tempdir().unwrap(),
            on_disk: Some(on_disk),
            lock: None,
        }
    }
}

fn named() -> tempfile::Builder<'static, 'static> {
    let mut folder = tempfile::Builder::new();
    folder.prefix(NAME);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        folder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    folder
}

fn in_memory(memory: &Path, room: u64) -> io::Result<(TempDir, File)> {
    let free = free(memory)?;
    if free < room {
        return Err(io::Error::other(format!("only {free} bytes free")));
    }
    let folder = named().tempdir_in(memory)?;
    let unnamed = folder.path().join("locking");
    let lock = File::create(&unnamed)?;
    lock.try_lock()?;
    std::fs::rename(unnamed, folder.path().join(LOCK))?;
    clear_ended(memory, folder.path())?;
    Ok((folder, lock))
}

/// How many bytes `memory` has free, or an error when it is no memory.
fn free(memory: &Path) -> io::Result<u64> {
    let said = Command::new("stat")
        .args(["-f", "-c", "%T %a %S"])
        .arg(memory)
        .output()?;
    let said = String::from_utf8_lossy(&said.stdout).into_owned();
    let mut fields = said.split_whitespace();
    let kind = fields.next();
    let mut number = || fields.next()?.parse::<u64>().ok();
    match (kind, number(), number()) {
        (Some("tmpfs"), Some(blocks), Some(size)) => Ok(blocks.saturating_mul(size)),
        _ => Err(io::Error::other("no memory to keep files in")),
    }
}

/// Deletes the state of this user's runs that ended before they could, as a killed one does: it
/// would hold memory until the machine restarts. `own` is this run's, whose owner is this user.
fn clear_ended(memory: &Path, own: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let user = std::fs::symlink_metadata(own)?.uid();
        for entry in std::fs::read_dir(memory)?.flatten() {
            let ours = entry.file_name().to_string_lossy().starts_with(NAME)
                && std::fs::symlink_metadata(entry.path())
                    .is_ok_and(|entry| entry.is_dir() && entry.uid() == user);
            if !ours {
                continue;
            }
            // Held until the folder is gone, so no two runs clear the same one. This run's own
            // is locked too.
            let Ok(lock) = File::open(entry.path().join(LOCK)) else {
                continue;
            };
            if lock.try_lock().is_ok()
                && let Err(error) = std::fs::remove_dir_all(entry.path())
            {
                eprintln!("{} stays: {error}", entry.path().display());
            }
        }
    }
    Ok(())
}

/// A folder in memory for a test of its own, or none where the machine has no such place.
#[cfg(target_os = "linux")]
fn memory_of_a_test() -> Option<TempDir> {
    free(Path::new(MEMORY)).ok()?;
    tempfile::tempdir_in(MEMORY).ok()
}

#[cfg(target_os = "linux")]
pub(crate) fn the_state_goes_to_disk_when_memory_cannot_hold_it() {
    use std::os::unix::fs::PermissionsExt as _;
    let Some(memory) = memory_of_a_test() else {
        return;
    };
    let base = memory.path();
    let state = State::in_memory_or_on_disk(base, 1);
    assert_eq!(state.on_disk, None, "nothing is wrong with it");
    assert!(
        state.folder.path().starts_with(base),
        "memory with room holds the state"
    );

    let on_disk = |memory: &Path, room: u64, why: &str| {
        let state = State::in_memory_or_on_disk(memory, room);
        assert!(!state.folder.path().starts_with(base), "{why}");
        assert!(state.on_disk.is_some(), "{why}");
        std::fs::write(state.folder.path().join("file"), "kept").unwrap();
    };
    on_disk(base, u64::MAX, "too little room");
    on_disk(&base.join("missing"), 1, "no such folder");
    on_disk(Path::new("/proc"), 1, "no memory");
    std::fs::set_permissions(base, std::fs::Permissions::from_mode(0o500)).unwrap();
    // Root may write there all the same.
    if File::create(base.join("file")).is_err() {
        on_disk(base, 1, "not writable");
    }
    std::fs::set_permissions(base, std::fs::Permissions::from_mode(0o700)).unwrap();
}

#[cfg(target_os = "linux")]
pub(crate) fn only_the_state_of_an_ended_run_is_cleared() {
    let Some(memory) = memory_of_a_test() else {
        return;
    };
    let base = memory.path();
    let live = State::in_memory_or_on_disk(base, 1);
    // A run that was killed: its folder stays, its lock went with it.
    let State { folder, lock, .. } = State::in_memory_or_on_disk(base, 1);
    let ended = folder.keep();
    // Unlocked, not just closed: a browser another test starts at this moment holds a copy of
    // every open file until it runs its own program.
    lock.unwrap().unlock().unwrap();
    // One that is just starting, and what other programs keep there.
    let starting = named().tempdir_in(base).unwrap();
    std::fs::write(starting.path().join("locking"), "").unwrap();
    let other = base.join("other");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join(LOCK), "").unwrap();
    // A link of that name leads to a folder that would pass for an ended run's.
    let link = base.join(format!("{NAME}link"));
    std::os::unix::fs::symlink(&other, &link).unwrap();

    let next = State::in_memory_or_on_disk(base, 1);
    assert_eq!(next.on_disk, None, "the next run still finds room");
    assert!(!ended.exists(), "the ended run's state is gone");
    for kept in [
        live.folder.path(),
        starting.path(),
        &other.join(LOCK),
        &link,
        next.folder.path(),
    ] {
        assert!(kept.exists(), "{} was deleted", kept.display());
    }
}
