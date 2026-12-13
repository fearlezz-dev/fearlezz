//! `sync`: sends the journal's unsent signals to the person's space on the proof host, one
//! process per machine, and holds a socket to the space that tells what the person said there,
//! kept for hooks to read (`down.rs`). A hook starts it when none runs; it ends after a minute
//! with nothing sent or heard, unless a hook waits on an ask or a session at work is marked full
//! send or asked for its status. The host keeps each signal once by its session and `n`, so
//! sending again is safe.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use fearlezz_track::Batch;

use crate::socket::{Opened, Socket};
use crate::{VERSION, dirs, down, journal, socket};

/// The most signals in one call.
const BATCH: usize = 200;

/// How long a background sync runs on without sending or hearing anything, when nothing it
/// holds the socket for is open.
const IDLE: Duration = Duration::from_secs(60);

/// How often a background sync looks for new signals.
const POLL: Duration = Duration::from_secs(1);

/// The longest wait before trying the host again.
const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// How long before asking a host that has no socket route again.
const NO_SOCKET: Duration = Duration::from_mins(10);

/// How a sync runs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Started by a hook: sends as signals come and holds the socket, until a minute passes
    /// without sending or hearing anything and nothing it holds the socket for is open.
    Background,
    /// Sends what is unsent now and ends, failing on the first error.
    Once,
}

/// What the host said of a batch.
enum Answer {
    /// It keeps every signal of the batch.
    Accepted,
    /// The sign in does not hold.
    Refused,
    /// It will never take this batch as it is (a 4xx other than 401, 408 and 429).
    Rejected(u16),
}

/// How long a background sync stays up with nothing to do: `FEARLEZZ_COMPANION_IDLE_SECS`
/// when set (the tests shorten it), else a minute.
fn idle() -> Duration {
    std::env::var("FEARLEZZ_COMPANION_IDLE_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .map_or(IDLE, Duration::from_secs)
}

/// Runs a sync.
pub(crate) fn run(mode: Mode) -> Result<(), String> {
    let state = dirs::state().ok_or("HOME is not set, so there is no state folder")?;
    let host = dirs::host();
    loop {
        let held = journal::hold_sync(&state)
            .map_err(|e| format!("cannot lock {}: {e}", state.display()))?;
        let Some(held) = held else {
            return match mode {
                Mode::Background => Ok(()),
                Mode::Once => Err("another sync runs now; it sends the journal".into()),
            };
        };
        let sent = send(&state, &host, mode);
        let trimmed = journal::trim(&state).map_err(|e| format!("trimming the journal: {e}"));
        down::trim(&state);
        drop(held);
        let result = sent.and(trimmed);
        // A hook that appended, or began to wait, while this sync was ending saw it running
        // and started none.
        let more = mode == Mode::Background
            && result.is_ok()
            && dirs::login(&host).is_some()
            && (journal::unsent(&state, 1).is_ok_and(|u| !u.signals.is_empty())
                || down::needed(&state));
        if !more {
            return result;
        }
    }
}

/// The socket of a background sync, opened again after it fails.
struct Held {
    socket: Option<Socket>,
    next: Instant,
    backoff: Duration,
}

impl Held {
    /// Opens the socket when it is closed and due; Err when the host refuses the sign in.
    fn keep_open(&mut self, state: &Path, host: &str, token: &str) -> Result<(), ()> {
        if self.socket.is_some() || Instant::now() < self.next {
            return Ok(());
        }
        match socket::open(host, token) {
            Opened::Open(socket) => {
                self.socket = Some(*socket);
                self.backoff = Duration::from_secs(1);
            }
            Opened::Refused => return Err(()),
            Opened::Missing => self.next = Instant::now() + NO_SOCKET,
            Opened::Failed => self.failed(state),
        }
        Ok(())
    }

    fn failed(&mut self, state: &Path) {
        self.socket = None;
        down::forget_marks(state);
        self.next = Instant::now() + self.backoff;
        self.backoff = (self.backoff * 2).min(MAX_BACKOFF);
    }

    /// Waits up to `wait` for what the space says and keeps it; whether it said anything.
    fn listen(&mut self, state: &Path, wait: Duration) -> bool {
        let Some(socket) = self.socket.as_mut() else {
            std::thread::sleep(wait);
            return false;
        };
        let Ok(said) = socket.read(wait) else {
            self.failed(state);
            return false;
        };
        for down in &said {
            drop(down::apply(state, down));
        }
        // What this build does not know is not heard.
        said.iter().any(|d| *d != fearlezz_track::Down::Other)
    }
}

fn send(state: &Path, host: &str, mode: Mode) -> Result<(), String> {
    down::forget_marks(state);
    let sent = sending(state, host, mode);
    down::forget_marks(state);
    sent
}

fn sending(state: &Path, host: &str, mode: Mode) -> Result<(), String> {
    let idle = idle();
    let mut progress = Instant::now();
    let mut backoff = Duration::from_secs(1);
    let mut retry = Instant::now();
    let mut size = BATCH;
    let mut held = Held {
        socket: None,
        next: Instant::now(),
        backoff: Duration::from_secs(1),
    };
    loop {
        // Read each time, so signing in or out while it runs counts.
        let stamp = dirs::login_stamp();
        let Some(login) = dirs::login(host) else {
            if mode == Mode::Once {
                println!(
                    "not signed in to {host}, so nothing was sent; the journal keeps every signal"
                );
                println!("next: fearlezz setup login");
            }
            return Ok(());
        };
        let refused = || {
            // Hooks start no sync again until the sign in changes.
            drop(journal::note_refused(state, stamp.as_deref()));
            format!(
                "{host} does not take the sign in of {}; the journal keeps every signal: run fearlezz setup login",
                login.login
            )
        };
        if mode == Mode::Background && held.keep_open(state, host, &login.token).is_err() {
            return Err(refused());
        }
        let unsent =
            journal::unsent(state, size).map_err(|e| format!("reading the journal: {e}"))?;
        if unsent.signals.is_empty() || Instant::now() < retry {
            if unsent.signals.is_empty() && unsent.end > unsent.start {
                // Only lines that are no signal: pass them over.
                journal::mark_sent(state, unsent.end).map_err(|e| e.to_string())?;
            }
            if mode == Mode::Once {
                return Ok(());
            }
            if held.listen(state, POLL) {
                progress = Instant::now();
            }
            if unsent.signals.is_empty() && progress.elapsed() >= idle && !down::needed(state) {
                return Ok(());
            }
            continue;
        }
        let count = unsent.signals.len();
        let batch = Batch {
            signals: unsent.signals,
        };
        match post(state, host, &login.token, &batch) {
            Ok(Answer::Accepted) => {
                journal::mark_sent(state, unsent.end).map_err(|e| e.to_string())?;
                drop(journal::note_refused(state, None));
                if mode == Mode::Once {
                    println!("sent {count} signals to {host}");
                }
                progress = Instant::now();
                backoff = Duration::from_secs(1);
                size = BATCH;
            }
            Ok(Answer::Refused) => return Err(refused()),
            // Halved until the one signal it will not take is found, which is passed over, so
            // it never holds up the signals after it.
            Ok(Answer::Rejected(_)) if count > 1 => size = count / 2,
            Ok(Answer::Rejected(code)) => {
                journal::mark_sent(state, unsent.end).map_err(|e| e.to_string())?;
                if mode == Mode::Once {
                    eprintln!("{host} answered {code} to a signal, so it was passed over");
                }
                size = BATCH;
            }
            Err(e)
                if mode == Mode::Once || (progress.elapsed() >= idle && !down::needed(state)) =>
            {
                return Err(e);
            }
            Err(_) => {
                retry = Instant::now() + backoff;
                backoff = (backoff * 2).min(MAX_BACKOFF);
            }
        }
    }
}

/// Sends `batch` to `host` with `token`, through curl: the token goes in curl's config on its
/// stdin, never in its arguments.
fn post(state: &Path, host: &str, token: &str, batch: &Batch) -> Result<Answer, String> {
    if token.contains(['\n', '\r']) {
        return Err("the sign in's token is not one line: run fearlezz setup login".into());
    }
    let body = state.join("batch.json");
    let json = serde_json::to_vec(batch).map_err(|e| e.to_string())?;
    std::fs::write(&body, json).map_err(|e| format!("writing {}: {e}", body.display()))?;
    let url = format!("{host}/api/track/v1/signals");
    let mut cmd = Command::new("curl");
    cmd.args(["-sS", "-K", "-", "-X", "POST", "-w", "\n%{http_code}"])
        .args(["--connect-timeout", "10", "--max-time", "60"])
        .args(["-H", &format!("User-Agent: fearlezz-companion/{VERSION}")])
        .args(["-H", "Expect:", "-H", "Content-Type: application/json"])
        .arg("--data-binary")
        .arg(format!("@{}", body.display()))
        .arg(&url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("sending to the proof host needs curl: {e}"))?;
    let escaped = token.replace('\\', "\\\\").replace('"', "\\\"");
    if let Some(mut stdin) = child.stdin.take() {
        drop(writeln!(
            stdin,
            "header = \"Authorization: Bearer {escaped}\""
        ));
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    drop(std::fs::remove_file(&body));
    if !out.status.success() {
        return Err(format!(
            "POST {url} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let (answer, code) = text.rsplit_once('\n').unwrap_or(("", &text));
    match code.trim().parse::<u16>() {
        Ok(200..=299) => Ok(Answer::Accepted),
        Ok(401) => Ok(Answer::Refused),
        Ok(code @ 400..=499) if code != 408 && code != 429 => Ok(Answer::Rejected(code)),
        Ok(code) => Err(format!(
            "POST {url} answered {code}: {}",
            answer.chars().take(200).collect::<String>()
        )),
        Err(_) => Err(format!("POST {url} gave no status code")),
    }
}
