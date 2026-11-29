//! iOS simulators of Fearlezz's own, kept booted and leased one run at a time: a device
//! named `fearlezz <device type> <n>`, locked by its lease file in the user's cache
//! folder. A run gets a free one (a busy pool grows by one), and before it every app ends,
//! the apps a run installed are removed and the keychain reset, so a look's two sides start
//! alike; after it the apps it started end, not the system's own it found running. A device
//! stays booted for the next run: a cold boot takes over a minute. Stills and films come
//! from `simctl io`, which needs no Screen Recording, so this runs on CI's macOS runners too.

use std::collections::BTreeSet;
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;

use super::{Frame, Parking, Unavailable, WindowInfo};
use crate::lease::{Lease, Mode};

/// simctl itself, found once through Apple's own xcrun (a Nix shell puts a shim first on
/// PATH that finds no SDK without the shell's DEVELOPER_DIR). It runs directly, not under
/// xcrun, so a signal to stop a recording reaches it rather than leaving it recording.
fn simctl_path() -> Result<&'static Path> {
    static PATH: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let out = Command::new("/usr/bin/xcrun")
            .args(["-f", "simctl"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())?;
        let path = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        path.is_file().then_some(path)
    })
    .as_deref()
    .context("xcrun finds no simctl")
}
/// How long `recordVideo` gets to start recording. A new device on CI's runners stays busy
/// with its first launches for minutes after it says it booted, and in bursts a film took up
/// to 28 s to start; waiting for it to settle first did not help, since the bursts come at
/// random.
const FILM_START: Duration = Duration::from_secs(60);
/// How long the simulator gets to finish writing a film once it stopped.
const FILM_WRITE: Duration = Duration::from_secs(30);
/// How long `recordVideo` gets to end once interrupted. On CI's runners it sometimes never
/// does, which held a run for an hour.
const FILM_END: Duration = Duration::from_secs(30);
/// How long a film records before it is interrupted. In its first second after saying
/// "Recording started", recordVideo on a busy Mac often dies of the interrupt without writing
/// the film, or never ends and leaves the device refusing every new recording (5 of 20 tries
/// under full load); after a second it ended well in 40 of 40.
const FILM_SETTLE: Duration = Duration::from_secs(2);
/// Long enough for a first boot of a new device, which took 76 s on a developer's Mac and
/// up to 274 s on CI's runners.
const BOOT: Duration = Duration::from_mins(5);
/// How long any other simctl command gets. On CI's runners `simctl terminate` sometimes
/// never returns.
const SIMCTL: Duration = Duration::from_mins(2);

/// None when this Mac has an iOS simulator runtime.
pub(crate) fn unavailable() -> Option<Unavailable> {
    let fix = "install Xcode, then an iOS simulator runtime: xcodebuild -downloadPlatform iOS";
    match list() {
        Ok(list) if list.newest_runtime().is_some() => None,
        Ok(_) => Some(Unavailable {
            why: "the iOS simulator has no iOS runtime here".into(),
            fix: fix.into(),
        }),
        Err(e) => Some(Unavailable {
            why: format!("the iOS simulator is not here ({e:#})"),
            fix: fix.into(),
        }),
    }
}

/// What `simctl list -j` says, the parts read here.
#[derive(Deserialize)]
struct List {
    devicetypes: Vec<DeviceType>,
    runtimes: Vec<Runtime>,
    /// Devices by runtime identifier.
    devices: std::collections::BTreeMap<String, Vec<Device>>,
}

#[derive(Deserialize)]
struct DeviceType {
    name: String,
    identifier: String,
}

#[derive(Deserialize)]
struct Runtime {
    identifier: String,
    name: String,
    version: String,
    platform: Option<String>,
    #[serde(rename = "isAvailable", default)]
    is_available: bool,
    #[serde(rename = "supportedDeviceTypes", default)]
    supported: Vec<DeviceType>,
}

#[derive(Deserialize)]
struct Device {
    name: String,
    udid: String,
    state: String,
    #[serde(rename = "isAvailable", default)]
    is_available: bool,
}

impl List {
    fn newest_runtime(&self) -> Option<&Runtime> {
        self.runtimes
            .iter()
            .filter(|r| r.is_available && r.platform.as_deref().unwrap_or("iOS") == "iOS")
            .filter(|r| r.name.starts_with("iOS"))
            .max_by_key(|r| version(&r.version))
    }

    /// The device type and runtime: the named type on the newest runtime that has it, or
    /// the newest plain iPhone on the newest runtime that has it.
    fn pick(&self, device: Option<&str>) -> Result<(&DeviceType, &Runtime)> {
        let newest = self
            .newest_runtime()
            .context("the iOS simulator has no iOS runtime here")?;
        // By default the newest plain iPhone ("iPhone 17"), not a Pro, Air or foldable one,
        // on the newest runtime that has it.
        let plain = |t: &&DeviceType| t.name.strip_prefix("iPhone ")?.parse::<u32>().ok();
        let name = match device {
            Some(name) => name,
            None => self
                .runtimes
                .iter()
                .filter(|r| r.is_available && r.name.starts_with("iOS"))
                .flat_map(|r| &r.supported)
                .filter(|t| plain(t).is_some())
                .max_by_key(plain)
                .map(|t| t.name.as_str())
                .with_context(|| {
                    format!(
                        "{} has no iPhone; name a device type with record's device, such as \
                         device = \"iPad Air 11-inch (M4)\"",
                        newest.name
                    )
                })?,
        };
        let kind = self
            .devicetypes
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(name))
            .with_context(|| {
                let iphones: Vec<&str> = newest.supported.iter().map(|t| t.name.as_str()).collect();
                format!(
                    "record: device = \"{name}\" is not a simulator device type here; {} has {}",
                    newest.name,
                    iphones.join(", ")
                )
            })?;
        let runtime = self
            .runtimes
            .iter()
            .filter(|r| r.is_available && r.name.starts_with("iOS"))
            .filter(|r| r.supported.iter().any(|t| t.identifier == kind.identifier))
            .max_by_key(|r| version(&r.version))
            .with_context(|| {
                format!(
                    "no iOS runtime here runs a {}; install one with xcodebuild \
                     -downloadPlatform iOS, or name another device type",
                    kind.name
                )
            })?;
        Ok((kind, runtime))
    }
}

/// "27.2" as (27, 2, 0), to order runtimes.
fn version(text: &str) -> (u32, u32, u32) {
    let mut parts = text.split('.').map(|p| p.parse().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn simctl(args: &[&str]) -> Result<String> {
    simctl_within(args, SIMCTL)
}

fn simctl_within(args: &[&str], limit: Duration) -> Result<String> {
    let mut cmd = Command::new(simctl_path()?);
    cmd.args(args);
    let out = finish(cmd, limit, &format!("simctl {}", args.join(" ")))?;
    if !out.status.success() {
        bail!(
            "simctl {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn list() -> Result<List> {
    let text = simctl(&["list", "-j", "devicetypes", "runtimes", "devices"])?;
    serde_json::from_str(&text).context("reading simctl's list")
}

/// A simulator leased for one run: booted, cleaned, and locked until dropped.
pub(crate) struct Simulator {
    udid: String,
    name: String,
    /// `--display=<n>` for a device with more than one screen (a foldable): its primary.
    display: Option<String>,
    /// The apps that ran once it was cleaned, by bundle id: the system's own, such as
    /// Spotlight, which come back when ended, so only the apps a run started end after it.
    idle: BTreeSet<String>,
    /// The device's `launchd_sim` as last found; a device booted again has another.
    launchd: std::cell::Cell<Option<i32>>,
    /// Held locked for the lease; closing it frees the device.
    _lease: Lease,
}

impl Simulator {
    /// Leases a booted simulator of `device` (by default the newest plain iPhone on the newest
    /// runtime), creating and booting one when every one is busy or there is none yet.
    /// A check that `films` gets a device whose recorder is free.
    pub(crate) fn lease(
        device: Option<&str>,
        films: bool,
        log: &mut impl std::io::Write,
    ) -> Result<Self> {
        let clock = std::time::Instant::now();
        // Listing, creating and locking happen under the pool's lock, so two runs never take
        // the same device or make two of one name.
        let pool = Lease::take(&locks()?.join("pool.lock"), Mode::Only)?;
        let list = list()?;
        let (kind, runtime) = list.pick(device)?;
        let prefix = format!("fearlezz {} ", kind.name);
        let ours: Vec<&Device> = list
            .devices
            .get(&runtime.identifier)
            .into_iter()
            .flatten()
            .filter(|d| d.is_available && d.name.starts_with(&prefix))
            .collect();
        let mut leased = None;
        for d in &ours {
            if let Some(lock) = lock_device(&d.udid)? {
                leased = Some((d.udid.clone(), d.name.clone(), d.state == "Booted", lock));
                break;
            }
        }
        let (udid, name, booted, lock) = if let Some(l) = leased {
            l
        } else {
            let name = format!("{prefix}{}", ours.len() + 1);
            let udid = simctl(&["create", &name, &kind.identifier, &runtime.identifier])?
                .trim()
                .to_string();
            writeln!(log, "record: made the simulator {name} ({})", runtime.name)?;
            let lock = lock_device(&udid)?.context("a new simulator is already leased")?;
            (udid, name, false, lock)
        };
        drop(pool);
        let mut sim = Simulator {
            udid,
            name,
            display: None,
            idle: BTreeSet::new(),
            launchd: std::cell::Cell::new(None),
            _lease: lock,
        };
        if !booted {
            let clock = std::time::Instant::now();
            writeln!(log, "record: booting {}", sim.name)?;
            match simctl_within(&["boot", &sim.udid], BOOT) {
                // Another tool booted it meanwhile.
                Err(e) if !format!("{e:#}").contains("current state: Booted") => {
                    return Err(e.context(format!("booting the simulator {}", sim.name)));
                }
                _ => {}
            }
            sim.boot_status()?;
            writeln!(
                log,
                "record: booted {} in {:.0} s",
                sim.name,
                clock.elapsed().as_secs_f64()
            )?;
        }
        sim.clean()?;
        sim.display = sim.primary_display()?;
        if films {
            sim.free_recorder(log)?;
        }
        sim.idle = sim.running()?.into_iter().map(|(_, app)| app).collect();
        writeln!(
            log,
            "record: on the simulator {} ({}) in {:.0} s",
            sim.name,
            sim.udid,
            clock.elapsed().as_secs_f64()
        )?;
        Ok(sim)
    }

    /// Its id, for `FEARLEZZ_DEVICE` (`flutter test -d`, `simctl launch`).
    pub(crate) fn udid(&self) -> &str {
        &self.udid
    }

    fn boot_status(&self) -> Result<()> {
        let mut child = Command::new(simctl_path()?)
            .args(["bootstatus", &self.udid, "-b"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let clock = std::time::Instant::now();
        loop {
            if child.try_wait()?.is_some() {
                let out = child.wait_with_output()?;
                if out.status.success() {
                    return Ok(());
                }
                bail!(
                    "the simulator {} did not boot: {}",
                    self.name,
                    String::from_utf8_lossy(&out.stderr).trim()
                );
            }
            if clock.elapsed() >= BOOT {
                drop(child.kill());
                bail!(
                    "the simulator {} did not boot in {} s",
                    self.name,
                    BOOT.as_secs()
                );
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    /// Starts `recordVideo`, which says "Recording started" once frames are being written,
    /// or why it cannot before it exits.
    fn start_film(&self, path: &Path) -> Result<Film> {
        let mut recorder = Command::new(simctl_path()?);
        recorder.args(self.io(
            "recordVideo",
            &["--codec=h264", "--force", &path.to_string_lossy()],
        ));
        start_recording(recorder, path, FILM_START)
    }

    /// A device keeps the recording of a client that was killed, or that died of its
    /// interrupt on a busy Mac, and then refuses every new one. A trial film finds that while
    /// the device is leased, before the check's command starts, and booting the device again
    /// ends it. The trial must end well itself, or it leaves the device holding its recording.
    fn free_recorder(&self, log: &mut impl std::io::Write) -> Result<()> {
        let trial = tempfile::Builder::new().suffix(".mp4").tempfile()?;
        let held = match self.start_film(trial.path()) {
            Ok(mut film) => match end(&mut film.child, film.started, FILM_END) {
                Ok(status) if status.success() => return Ok(()),
                Ok(status) => format!("ended its trial recording with {status}"),
                Err(e) => format!("did not end its trial recording: {e:#}"),
            },
            Err(e) if format!("{e:#}").contains("already in progress") => {
                "still held a recording a stopped run left".into()
            }
            Err(e) => return Err(e),
        };
        writeln!(log, "record: {} {held}; booting it again", self.name)?;
        simctl(&["shutdown", &self.udid])?;
        simctl_within(&["boot", &self.udid], BOOT)?;
        self.boot_status()
    }

    /// The primary display of a device with several, which `simctl io` asks to be named:
    /// a trial still says which there are. Right after a boot on CI's runners a still took
    /// up to 131 s, so it gets the boot's time.
    fn primary_display(&self) -> Result<Option<String>> {
        let trial = tempfile::Builder::new().suffix(".png").tempfile()?;
        let path = trial.path().to_string_lossy().into_owned();
        let Err(e) = simctl_within(&["io", &self.udid, "screenshot", "--type=png", &path], BOOT)
        else {
            return Ok(None);
        };
        Ok(Some(primary_in(&format!("{e:#}")).with_context(|| {
            format!("taking a still of the simulator {}: {e:#}", self.name)
        })?))
    }

    /// `simctl io <udid> <command> <rest>`, on the primary display.
    fn io(&self, command: &str, rest: &[&str]) -> Vec<String> {
        let mut all = vec!["io".to_string(), self.udid.clone(), command.to_string()];
        all.extend(self.display.clone());
        all.extend(rest.iter().map(|a| (*a).to_string()));
        all
    }

    /// Ends every app that runs, removes every app a run installed and resets the keychain.
    fn clean(&self) -> Result<()> {
        self.end_apps(&BTreeSet::new())?;
        for bundle in self.installed()? {
            simctl(&["uninstall", &self.udid, &bundle])?;
        }
        simctl(&["keychain", &self.udid, "reset"])?;
        Ok(())
    }

    /// Ends every app that runs but those in `keep`. A recording a killed run left going is
    /// ended too: the device takes one at a time.
    fn end_apps(&self, keep: &BTreeSet<String>) -> Result<()> {
        drop(
            Command::new("pkill")
                .args([
                    "-INT",
                    "-f",
                    &format!("simctl io {} recordVideo", self.udid),
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status(),
        );
        for (_, app) in self.running()? {
            if !keep.contains(&app) {
                drop(simctl(&["terminate", &self.udid, &app]));
            }
        }
        Ok(())
    }

    /// The bundle ids of apps a user installed (not the system's own).
    fn installed(&self) -> Result<Vec<String>> {
        let plist = simctl(&["listapps", &self.udid])?;
        let mut convert = Command::new("plutil")
            .args(["-convert", "json", "-o", "-", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("running plutil")?;
        std::io::Write::write_all(
            &mut convert.stdin.take().context("plutil's input")?,
            plist.as_bytes(),
        )?;
        let out = convert.wait_with_output()?;
        let apps: serde_json::Map<String, serde_json::Value> =
            serde_json::from_slice(&out.stdout).context("reading simctl's list of apps")?;
        Ok(apps
            .into_iter()
            .filter(|(_, app)| app["ApplicationType"] == "User")
            .map(|(bundle, _)| bundle)
            .collect())
    }

    /// The apps running, as (pid, bundle id). The device's processes are this Mac's own,
    /// started by the device's `launchd_sim`, and an app's names its launchd job
    /// (`UIKitApplication:<bundle id>[...]`) in its XPC_SERVICE_NAME, so the kernel says
    /// which run in milliseconds. `simctl spawn <udid> launchctl list` says the same by
    /// starting a process inside the device: 0.4 s on an idle Mac, over 120 s on a loaded one
    /// or when the device's launchd stalls, and the recorder asks this while it waits for the
    /// app, where a check's budget could not stop it.
    fn running(&self) -> Result<Vec<(i32, String)>> {
        let launchd = self.launchd().with_context(|| {
            format!(
                "the simulator {} has no launchd_sim running on this Mac",
                self.name
            )
        })?;
        Ok(super::children(launchd)
            .into_iter()
            .filter_map(|pid| {
                let started = super::started_with(pid)?;
                let job = started
                    .env
                    .iter()
                    .find_map(|v| v.strip_prefix("XPC_SERVICE_NAME="))?;
                Some((pid, app_of(job)?))
            })
            .collect())
    }

    /// The device's `launchd_sim`, started with the device's folder
    /// (`launchd_sim <...>/Devices/<udid>/data/var/run/launchd_bootstrap.plist`): the one
    /// found last while it still is, else looked for among every process, which takes about
    /// 10 ms where the recorder lists apps every 10 ms.
    fn launchd(&self) -> Option<i32> {
        let folder = format!("/Devices/{}/", self.udid);
        let ours = |pid: i32| {
            super::process_path(pid).is_some_and(|p| p.ends_with("/launchd_sim"))
                && super::started_with(pid)
                    .is_some_and(|s| s.args.iter().any(|a| a.contains(&folder)))
        };
        if let Some(pid) = self.launchd.get().filter(|pid| ours(*pid)) {
            return Some(pid);
        }
        let pid = super::processes().into_iter().find(|pid| ours(*pid));
        self.launchd.set(pid);
        pid
    }
}

/// `--display=1` from simctl's "Cannot choose between 2 displays" list, the line that
/// ends in "(primary)".
fn primary_in(message: &str) -> Option<String> {
    message
        .lines()
        .map(str::trim)
        .find(|l| l.contains("(primary)"))?
        .split_whitespace()
        .find(|w| w.starts_with("--display="))
        .map(str::to_string)
}

/// The bundle id of an app's launchd job, `UIKitApplication:com.x.app[ab12][rb-legacy]`;
/// None for any other job.
fn app_of(job: &str) -> Option<String> {
    let label = job.strip_prefix("UIKitApplication:")?;
    let bundle = label.split('[').next()?;
    Some(bundle.to_string())
}

impl Drop for Simulator {
    fn drop(&mut self) {
        // Left booted for the next run, which ends every app, removes the apps and resets the
        // keychain first; the apps this run started end now, so an idle device runs none of
        // them.
        drop(self.end_apps(&self.idle));
    }
}

/// Where the leases are locked: one folder per user, read from HOME alone, since the
/// simulators are the user's whatever TMPDIR or XDG_CACHE_HOME a process has.
fn locks() -> Result<PathBuf> {
    let home =
        std::env::var_os("HOME").context("HOME is not set, so simulators cannot be leased")?;
    Ok(PathBuf::from(home).join("Library/Caches/fearlezz/simulators"))
}

/// The lease of a device, taken without waiting; None when another run holds it.
fn lock_device(udid: &str) -> Result<Option<Lease>> {
    Lease::try_take(&locks()?.join(format!("{udid}.lock")), Mode::Only)
}

/// Whether the film at `path` is whole: there, not empty, and no temporary file of the
/// simulator's (`<name>.sb-...`) still beside it.
fn written(path: &Path) -> bool {
    let whole = std::fs::metadata(path).is_ok_and(|m| m.len() > 0);
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return whole;
    };
    let temporary = format!("{}.sb-", name.to_string_lossy());
    whole
        && std::fs::read_dir(dir).is_ok_and(|entries| {
            !entries
                .flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with(&temporary))
        })
}

/// A PNG's width and height, from its header.
fn png_size(path: &Path) -> Result<(usize, usize)> {
    let bytes = std::fs::read(path)?;
    let at = |i: usize| {
        let word = bytes.get(i..i + 4)?.try_into().ok()?;
        usize::try_from(u32::from_be_bytes(word)).ok()
    };
    match (bytes.get(1..4), at(16), at(20)) {
        (Some(b"PNG"), Some(width), Some(height)) => Ok((width, height)),
        _ => bail!("{} is not a PNG", path.display()),
    }
}

impl super::Screen for Simulator {
    type Film = Film;

    /// The apps running on the device, each as one window of the whole screen: a phone
    /// shows one app at a time. Its size is unknown until a still, and only ever compared
    /// with the size filter of [`super::choose`].
    fn windows(&mut self) -> Result<Vec<WindowInfo>> {
        Ok(self
            .running()?
            .into_iter()
            .map(|(pid, bundle)| WindowInfo {
                id: pid.unsigned_abs(),
                pid,
                app: bundle.clone(),
                bundle,
                title: String::new(),
                x: 0.0,
                y: 0.0,
                width: 1000.0,
                height: 1000.0,
            })
            .collect())
    }

    fn still(&mut self, _window: u32, path: &Path, _frame: &Frame) -> Result<(usize, usize)> {
        let args = self.io("screenshot", &["--type=png", &path.to_string_lossy()]);
        simctl(&args.iter().map(String::as_str).collect::<Vec<_>>())?;
        png_size(path)
    }

    fn film(&mut self, _window: u32, path: &Path, _frame: &Frame) -> Result<Film> {
        self.start_film(path)
    }

    fn park(&mut self, _window: u32) -> Result<Parking> {
        Ok(Parking::Parked("(a simulator of Fearlezz's own)".into()))
    }

    fn front(&mut self) -> Result<i32> {
        bail!("a simulator of Fearlezz's own has no app in front on this Mac")
    }

    fn bring_front(&mut self, _pid: i32) -> Result<()> {
        Ok(())
    }

    fn put_back(&mut self) -> Result<usize> {
        Ok(0)
    }
}

/// Starts `recorder` (`simctl io recordVideo`), which says "Recording started" once frames are
/// being written, or why it cannot before it exits, within `limit`.
fn start_recording(mut recorder: Command, path: &Path, limit: Duration) -> Result<Film> {
    let mut child = recorder
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .context("starting simctl recordVideo")?;
    let stderr = child.stderr.take().context("recordVideo's output")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // Every line, read to the end, so recordVideo never writes into a closed pipe;
        // None once it closed its output.
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            drop(tx.send(Some(line)));
        }
        drop(tx.send(None));
    });
    let deadline = std::time::Instant::now() + limit;
    let mut said = Vec::new();
    let mut film = Film {
        child,
        path: path.to_path_buf(),
        started: std::time::Instant::now(),
    };
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok(Some(line)) if line.contains("Recording started") => {
                film.started = std::time::Instant::now();
                return Ok(film);
            }
            Ok(Some(line)) => said.push(line),
            Ok(None) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                drop(end(&mut film.child, film.started, FILM_END));
                bail!(
                    "simctl recordVideo ended before recording: {}",
                    said.join(" ")
                );
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                // Dropping the film interrupts it, so the device ends the recording too.
                drop(film);
                bail!(
                    "simctl recordVideo did not start in {} s: {}",
                    limit.as_secs(),
                    said.join(" ")
                );
            }
        }
    }
}

/// A film `simctl io recordVideo` writes; it records only frames that change, so a still
/// screen makes a short file.
pub(crate) struct Film {
    child: Child,
    path: PathBuf,
    /// When recordVideo said it started recording.
    started: std::time::Instant,
}

/// A film dropped without [`Filming::stop`] (the recorder failed) still ends, so no
/// recording runs on into the device's next lease.
impl Drop for Film {
    fn drop(&mut self) {
        drop(end(&mut self.child, self.started, FILM_END));
    }
}

/// Runs `cmd` to its end with its output read, or kills it once it has run `limit` and says
/// `what` did not end.
fn finish(mut cmd: Command, limit: Duration, what: &str) -> Result<Output> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("running {what}"))?;
    // Both pipes read while it runs, so a full one never holds it.
    let stdout = read_all(child.stdout.take());
    let stderr = read_all(child.stderr.take());
    let Some(status) = wait_within(&mut child, limit)? else {
        drop(child.kill());
        drop(child.wait());
        bail!("{what} did not end in {} s", limit.as_secs());
    };
    Ok(Output {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

/// Everything `pipe` says until it closes, read on a thread of its own.
fn read_all<R: std::io::Read + Send + 'static>(
    pipe: Option<R>,
) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut p) = pipe {
            drop(p.read_to_end(&mut bytes));
        }
        bytes
    })
}

/// Interrupts a recording that still runs, once it has recorded [`FILM_SETTLE`] since it
/// `started`, and waits up to `limit` for it to end, killing it when it does not: a recording
/// that ignores its interrupt never holds a run.
fn end(child: &mut Child, started: std::time::Instant, limit: Duration) -> Result<ExitStatus> {
    let settled = FILM_SETTLE.saturating_sub(started.elapsed());
    if let Some(status) = wait_within(child, settled)? {
        return Ok(status);
    }
    interrupt(child);
    if let Some(status) = wait_within(child, limit)? {
        return Ok(status);
    }
    drop(child.kill());
    drop(child.wait());
    bail!(
        "simctl recordVideo did not end in {} s after its interrupt",
        limit.as_secs()
    );
}

/// The child's status once it ends, or None when it still runs after `limit`.
fn wait_within(child: &mut Child, limit: Duration) -> Result<Option<ExitStatus>> {
    let clock = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if clock.elapsed() >= limit {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// SIGINT, which ends `recordVideo` and writes its file.
fn interrupt(child: &Child) {
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: a signal to a child this film started and has not yet waited for.
        unsafe { libc::kill(pid, libc::SIGINT) };
    }
}

impl super::Filming for Film {
    fn ended(&mut self) -> bool {
        self.child.try_wait().ok().flatten().is_some()
    }

    fn stop(mut self) -> Result<()> {
        let status = end(&mut self.child, self.started, FILM_END)?;
        // The simulator writes the film beside it under a temporary name and moves it in,
        // sometimes after simctl has ended.
        let clock = std::time::Instant::now();
        while !written(&self.path) {
            if clock.elapsed() >= FILM_WRITE {
                bail!(
                    "simctl recordVideo ended with {status} and the film was not written in {} s",
                    FILM_WRITE.as_secs()
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_read_from_its_launchd_job_and_other_jobs_are_not() {
        assert_eq!(
            app_of("UIKitApplication:com.apple.Preferences[1d2c][rb-legacy]").as_deref(),
            Some("com.apple.Preferences")
        );
        assert_eq!(app_of("com.apple.backboardd"), None);
    }

    #[test]
    fn the_primary_display_is_read_from_simctls_list() {
        let message = "Cannot choose between 2 displays. Specify one with --display:\n    \
                       --display=3  LCD-1 (primary-1) 2007x2853\n    \
                       --display=1  LCD (primary) 1398x2034\nInvalid argument";
        assert_eq!(primary_in(message).as_deref(), Some("--display=1"));
    }

    #[test]
    fn a_film_is_whole_once_it_has_bytes_and_no_temporary_file_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let film = dir.path().join("home.mp4");
        assert!(!written(&film), "not there");
        std::fs::write(&film, b"").unwrap();
        assert!(!written(&film), "empty");
        std::fs::write(&film, b"film").unwrap();
        std::fs::write(dir.path().join("home.mp4.sb-c5fd9852-R18j5j"), b"more").unwrap();
        assert!(!written(&film), "still being written");
        std::fs::remove_file(dir.path().join("home.mp4.sb-c5fd9852-R18j5j")).unwrap();
        assert!(written(&film));
    }

    #[test]
    fn a_command_past_its_limit_is_stopped_and_named() {
        let clock = std::time::Instant::now();
        let mut sleep = Command::new("sleep");
        sleep.arg("30");
        let e = finish(sleep, Duration::from_secs(1), "sleep 30").unwrap_err();
        assert!(
            format!("{e:#}").contains("sleep 30 did not end in 1 s"),
            "{e:#}"
        );
        assert!(clock.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_command_within_its_limit_gives_its_output() {
        let mut echo = Command::new("sh");
        echo.args(["-c", "echo said; echo why >&2"]);
        let out = finish(echo, Duration::from_secs(10), "echo").unwrap();
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout), "said\n");
        assert_eq!(String::from_utf8_lossy(&out.stderr), "why\n");
    }

    #[test]
    fn a_recording_that_ignores_its_interrupt_is_killed_after_its_limit() {
        let clock = std::time::Instant::now();
        let mut deaf = Command::new("sh")
            .args(["-c", "trap '' INT; echo deaf; exec sleep 30"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        // Interrupted only once it ignores interrupts.
        let mut ready = String::new();
        BufReader::new(deaf.stdout.take().unwrap())
            .read_line(&mut ready)
            .unwrap();
        let e = end(&mut deaf, std::time::Instant::now(), Duration::from_secs(1)).unwrap_err();
        assert!(
            format!("{e:#}").contains("did not end in 1 s after its interrupt"),
            "{e:#}"
        );
        assert!(deaf.try_wait().unwrap().is_some(), "killed");
        assert!(clock.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_recording_stopped_as_it_starts_is_interrupted_once_it_handles_interrupts() {
        // Like recordVideo: it says it started, dies of an interrupt in its first second,
        // and ends well on one after that.
        let mut recorder = Command::new("/usr/bin/perl")
            .args([
                "-e",
                r#"$| = 1; print "started\n"; select(undef, undef, undef, 1); $SIG{INT} = sub { exit 0 }; sleep 30"#,
            ])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut started = String::new();
        BufReader::new(recorder.stdout.take().unwrap())
            .read_line(&mut started)
            .unwrap();
        let status = end(
            &mut recorder,
            std::time::Instant::now(),
            Duration::from_secs(10),
        )
        .unwrap();
        assert!(status.success(), "{status}");
    }

    #[test]
    fn a_film_that_starts_slowly_on_a_busy_runner_is_waited_for() {
        // Like recordVideo on a new device on CI's runners, which took up to 28 s to start.
        let dir = tempfile::tempdir().unwrap();
        let mut recorder = Command::new("sh");
        recorder.args([
            "-c",
            "sleep 16; echo 'Recording started' >&2; trap 'exit 0' INT; while :; do sleep 0.1; done",
        ]);
        let film = start_recording(recorder, &dir.path().join("home.mp4"), FILM_START);
        assert!(film.is_ok(), "{:#}", film.err().unwrap());
    }

    #[test]
    fn runtimes_order_by_version() {
        assert!(version("27.2") > version("26.5"));
        assert!(version("18.10") > version("18.9"));
    }
}
