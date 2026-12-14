//! ScreenCaptureKit's work, done in a helper process run from a copy of this binary at a path
//! no other live capture uses.
//!
//! replayd, the macOS service behind ScreenCaptureKit, tells its clients apart by executable
//! path: while two live processes started from the same file each hold a connection, it
//! interrupts both in a loop, and a still or film in flight never gets its answer, not even
//! once the other process ends. A connection lives as long as its process, and every
//! `fearlezz` on a machine is usually the one file, so two runs of different agents clash. So
//! this process never talks to ScreenCaptureKit itself: each capture leases a slot
//! (`capture/<n>` in the user's cache folder), keeps a copy of this binary there, and runs
//! `fearlezz setup capture` from it, which ends once its still or film is done.

use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, anyhow, bail};

use super::Frame;
use crate::lease::{Lease, Mode};
use crate::process::Failed;

/// The most a helper may take to start and answer: it lists the windows and then captures,
/// each within the recorder's own 15 s, and gives up by itself before this.
const BUDGET: Duration = Duration::from_secs(40);

/// What the helper prints once its film records.
const STARTED: &str = "started";

/// A leased slot: a copy of this binary no other live capture runs from.
pub(crate) struct Slot {
    lease: Lease,
    pub exe: PathBuf,
}

impl Slot {
    /// Lets `cmd`'s process hold the slot's lock as well, so the slot stays taken while the
    /// helper runs, also when this process lets go of it first or is killed.
    #[expect(
        unsafe_code,
        reason = "handing the lock's descriptor to the helper needs pre_exec and fcntl"
    )]
    fn share_with(&mut self, cmd: &mut Command) {
        use std::os::fd::AsRawFd as _;
        use std::os::unix::process::CommandExt as _;
        let fd = self.lease.file().as_raw_fd();
        // SAFETY: the closure runs in the child between fork and exec and only calls fcntl,
        // which is async signal safe, on a descriptor this process keeps open until then.
        unsafe {
            cmd.pre_exec(move || {
                if libc::fcntl(fd, libc::F_SETFD, 0) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
}

/// The first slot below `dir` no other capture holds, with an up to date copy of `exe`.
pub(crate) fn slot(dir: &Path, exe: &Path) -> Result<Slot> {
    let mut n = 0_u32;
    loop {
        if let Some(lease) = Lease::try_take(&dir.join(format!("{n}.lock")), Mode::Only)? {
            let copy = dir.join(n.to_string()).join("fearlezz");
            fresh(exe, &copy)?;
            return Ok(Slot { lease, exe: copy });
        }
        n += 1;
    }
}

/// Copies `exe` to `copy` unless the copy beside its stamp came from this very file. Only
/// the slot's holder writes it, so no capture runs from it meanwhile.
fn fresh(exe: &Path, copy: &Path) -> Result<()> {
    // Resolved, so an install through a symlink (a Nix profile) names the build it runs.
    let exe = &std::fs::canonicalize(exe).with_context(|| format!("reading {}", exe.display()))?;
    let meta = std::fs::metadata(exe).with_context(|| format!("reading {}", exe.display()))?;
    let stamp = format!(
        "{}\n{}\n{:?}\n",
        exe.display(),
        meta.len(),
        meta.modified()?
    );
    let stamp_path = copy.with_extension("stamp");
    if copy.exists() && crate::files::read_if_exists(&stamp_path)?.as_deref() == Some(&stamp) {
        return Ok(());
    }
    let dir = copy.parent().context("a copy has a folder")?;
    std::fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()))?;
    let new = copy.with_extension("new");
    std::fs::copy(exe, &new)
        .with_context(|| format!("copying {} to {}", exe.display(), new.display()))?;
    std::fs::rename(&new, copy).with_context(|| format!("writing {}", copy.display()))?;
    crate::files::write_atomic(&stamp_path, stamp)
}

/// A slot for a capture of this binary, and the helper's command from its copy.
fn helper(kind: &str, window: u32, path: &Path, frame: &Frame) -> Result<(Slot, Command)> {
    let exe = std::env::current_exe().context("finding this binary to copy for a capture")?;
    let mut slot = slot(&crate::files::UserDir::Cache.path()?.join("capture"), &exe)?;
    let mut cmd = Command::new(&slot.exe);
    slot.share_with(&mut cmd);
    cmd.args(["setup", "capture", kind, &window.to_string()])
        .arg(path)
        .arg(format!("--crop-top={}", frame.crop_top));
    Ok((slot, cmd))
}

/// What a helper that failed said: its own message, or why it did not answer.
fn failure(failed: Failed) -> anyhow::Error {
    match failed {
        Failed::Exit { stderr, .. } if !stderr.is_empty() => anyhow!(stderr),
        other @ (Failed::Start { .. } | Failed::Late { .. } | Failed::Exit { .. }) => {
            anyhow!(other)
        }
    }
}

/// Writes a still of `window` to `path` as PNG through a helper; returns its size in pixels.
pub(crate) fn still(window: u32, path: &Path, frame: &Frame) -> Result<(usize, usize)> {
    let (_slot, mut cmd) = helper("still", window, path, frame)?;
    let out = crate::process::read(&mut cmd, Some(BUDGET)).map_err(failure)?;
    let out = String::from_utf8_lossy(&out);
    let size = out
        .trim()
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
    size.with_context(|| format!("the capture helper printed no size: {}", out.trim()))
}

/// A film a helper records; it ends when its stdin closes.
pub(crate) struct Film {
    child: Child,
    stdin: Option<ChildStdin>,
    stderr: Option<JoinHandle<Vec<u8>>>,
    _slot: Slot,
}

/// Starts filming `window` into `path` (MP4) through a helper.
pub(crate) fn film(window: u32, path: &Path, frame: &Frame) -> Result<Film> {
    let (slot, mut cmd) = helper("film", window, path, frame)?;
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("running {}", slot.exe.display()))?;
    let stderr = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            drop(std::io::Read::read_to_end(&mut pipe, &mut bytes));
            bytes
        })
    });
    let (tx, rx) = mpsc::channel();
    if let Some(stdout) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                drop(tx.send(line));
            }
        });
    }
    let mut film = Film {
        stdin: child.stdin.take(),
        child,
        stderr,
        _slot: slot,
    };
    match rx.recv_timeout(BUDGET) {
        Ok(line) if line == STARTED => Ok(film),
        Ok(line) => bail!("the capture helper said {line:?} instead of starting the film"),
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(film.end()),
        Err(mpsc::RecvTimeoutError::Timeout) => {
            drop(film.child.kill());
            drop(film.child.wait());
            bail!("starting the film: the capture helper gave no answer in {BUDGET:?}")
        }
    }
}

impl Film {
    /// Why the helper ended without success, once it ended.
    fn end(&mut self) -> anyhow::Error {
        drop(self.child.wait());
        let said = self
            .stderr
            .take()
            .and_then(|t| t.join().ok())
            .map(|b| String::from_utf8_lossy(&b).trim().to_string())
            .unwrap_or_default();
        if said.is_empty() {
            anyhow!("the capture helper ended without a word")
        } else {
            anyhow!(said)
        }
    }
}

impl super::Filming for Film {
    fn ended(&mut self) -> bool {
        self.child.try_wait().is_ok_and(|s| s.is_some())
    }

    fn stop(mut self) -> Result<()> {
        drop(self.stdin.take());
        let since = Instant::now();
        loop {
            match self.child.try_wait()? {
                Some(status) if status.success() => return Ok(()),
                Some(_) => return Err(self.end()),
                None if since.elapsed() >= BUDGET => {
                    drop(self.child.kill());
                    drop(self.child.wait());
                    bail!("finishing the film: the capture helper gave no answer in {BUDGET:?}");
                }
                None => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }
}

/// The helper itself, `fearlezz setup capture`: one still or film through ScreenCaptureKit,
/// said on stdout for the `fearlezz` that started it (the still's size, or that the film
/// started), which then ends it by closing stdin. What failed goes to stderr.
pub(crate) fn serve(film: bool, window: u32, path: &Path, crop_top: f64) -> Result<()> {
    let frame = Frame { crop_top };
    let window = super::macos::capturable(window)?;
    if !film {
        let (w, h) = super::macos::still(&window, path, &frame)?;
        println!("{w}x{h}");
        return Ok(());
    }
    let mut recording = super::macos::start_film(&window, path, &frame)?;
    println!("{STARTED}");
    // The channel disconnects once stdin closes: the `fearlezz` that started this asks it
    // to stop, or ended itself.
    let (tx, closed) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        drop(std::io::copy(&mut std::io::stdin(), &mut std::io::sink()));
        drop(tx);
    });
    while closed.try_recv() == Err(mpsc::TryRecvError::Empty)
        && !super::Filming::ended(&mut recording)
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    super::Filming::stop(recording)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe(dir: &Path, content: &str) -> PathBuf {
        let path = dir.join("fearlezz");
        std::fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn captures_at_once_run_from_paths_of_their_own() {
        let dir = tempfile::tempdir().unwrap();
        let exe = exe(dir.path(), "build one");
        let slots = dir.path().join("capture");
        let first = slot(&slots, &exe).unwrap();
        let second = slot(&slots, &exe).unwrap();
        assert_ne!(
            first.exe, second.exe,
            "two live captures never share a path"
        );
        for s in [&first, &second] {
            assert_eq!(std::fs::read_to_string(&s.exe).unwrap(), "build one");
        }
        // Which free slot comes next is not asserted: a child another test forks at that
        // moment holds a copy of the freed lock until it execs.
        drop(first);
        let third = slot(&slots, &exe).unwrap();
        assert_ne!(third.exe, second.exe, "a held slot is never handed out");
    }

    #[test]
    fn a_helper_keeps_its_slot_after_this_process_lets_go() {
        let dir = tempfile::tempdir().unwrap();
        let exe = exe(dir.path(), "build one");
        let slots = dir.path().join("capture");
        let mut held = slot(&slots, &exe).unwrap();
        let mut cmd = Command::new("sleep");
        cmd.arg("30");
        held.share_with(&mut cmd);
        let mut helper = cmd.spawn().unwrap();
        let path = held.exe.clone();
        drop(held);
        let next = slot(&slots, &exe).unwrap();
        assert_ne!(next.exe, path, "the helper still runs from its copy");
        drop(next);
        helper.kill().unwrap();
        helper.wait().unwrap();
    }

    #[test]
    fn a_copy_of_another_build_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let slots = dir.path().join("capture");
        drop(slot(&slots, &exe(dir.path(), "build one")).unwrap());
        let taken = slot(&slots, &exe(dir.path(), "build two, longer")).unwrap();
        assert_eq!(
            std::fs::read_to_string(&taken.exe).unwrap(),
            "build two, longer"
        );
    }
}
