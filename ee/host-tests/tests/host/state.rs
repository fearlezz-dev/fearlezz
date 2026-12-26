//! Where the worker keeps its database and files while the tests run: in memory where the
//! machine has room, for the worker syncs its database on every commit, on the thread that serves
//! its requests, and on a disk other work keeps busy it stands still for as long as a sync takes.
//! The state only has to outlive its run, so it loses nothing by never reaching a disk.

use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

/// Memory as a folder, on Linux.
const MEMORY: &str = "/dev/shm";
/// The room asked of it, in KiB: a run leaves about 100 MB, and a container may give it only 64.
const ROOM: u64 = 1024 * 1024;
/// How every state folder is named, before the process id of the tests it belongs to.
const NAME: &str = "fearlezz-host-tests-";

/// A new folder for the state, which only its user may open.
pub(crate) fn folder() -> TempDir {
    let mut folder = tempfile::Builder::new();
    let name = format!("{NAME}{}-", std::process::id());
    folder.prefix(&name);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        folder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    match memory() {
        Some(memory) => {
            clear_killed(memory);
            folder.tempdir_in(memory)
        }
        None => folder.tempdir(),
    }
    .unwrap()
}

/// Memory as a folder, where the machine has one with room for the state.
pub(crate) fn memory() -> Option<&'static Path> {
    let mounts = std::fs::read_to_string("/proc/mounts").ok()?;
    let mounted = mounts.lines().any(|mount| {
        let mut fields = mount.split(' ').skip(1);
        fields.next() == Some(MEMORY) && fields.next() == Some("tmpfs")
    });
    if !mounted {
        return None;
    }
    let said = Command::new("df").args(["-Pk", MEMORY]).output().ok()?;
    let said = String::from_utf8(said.stdout).ok()?;
    let free: u64 = said
        .lines()
        .nth(1)?
        .split_whitespace()
        .nth(3)?
        .parse()
        .ok()?;
    (free >= ROOM).then_some(Path::new(MEMORY))
}

/// Deletes the state of runs that were killed before they could, which would hold memory until
/// the machine restarts.
fn clear_killed(memory: &Path) {
    for entry in std::fs::read_dir(memory).unwrap().flatten() {
        let name = entry.file_name();
        let owner = name.to_str().and_then(|name| {
            name.strip_prefix(NAME)?
                .split('-')
                .next()?
                .parse::<u32>()
                .ok()
        });
        if let Some(owner) = owner
            && !Path::new("/proc").join(owner.to_string()).exists()
            && let Err(error) = std::fs::remove_dir_all(entry.path())
        {
            eprintln!("{} stays: {error}", entry.path().display());
        }
    }
}
