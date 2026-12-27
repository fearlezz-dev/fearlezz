//! The proof host under `wrangler dev --local`: built by wrangler's build command, with its D1
//! migrations applied and every setting passed as `--var`, against the fake GitHub. One runs
//! for all the tests and is stopped after the last.

use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::state::State;

/// The audience CI asks its OIDC token for: the host's origin in production.
pub const AUDIENCE: &str = "https://proof.test";
/// The issuer of Actions OIDC tokens.
pub const ISSUER: &str = "https://token.actions.githubusercontent.com";
pub const INSTALL_URL: &str = "https://github.com/apps/fearlezz/installations/new";
/// Signs the sign in cookie and the grants of the files origin.
pub const SIGNING_KEY: &str = "a signing key only the tests know";
/// The lowest CLI version the host takes in the tests.
pub(crate) const CLI_MINIMUM: &str = "0.5.4";
/// The secret GitHub signs the app's webhooks with.
pub const WEBHOOK_SECRET: &str = "a webhook secret only the tests know";

pub struct Worker {
    /// The app origin, where people sign in and CI uploads.
    pub url: String,
    /// The files origin: the same worker under another host name, as a browser sees another site.
    pub files: String,
    /// wrangler, the leader of a process group that holds workerd too.
    child: Mutex<Option<Child>>,
    state: State,
    /// Apart from the state, so that it outlives a run that is killed.
    logs: tempfile::TempDir,
}

/// The features the tests build the worker with: the routes only tests have, as `/__test/sql`.
const FEATURES: (&str, &str) = ("HOST_FEATURES", "test-hooks");

/// Builds the worker before the tests leave the machine's network: a first build may have to fetch
/// crates, packages and tools. `wrangler dev` builds it again when it starts, by then from what is here.
#[cfg(target_os = "linux")]
pub(crate) fn build() {
    let host = Path::new(env!("CARGO_MANIFEST_DIR")).join("../host");
    let out = tempfile::tempdir().unwrap();
    // A dry run only builds: it signs in nowhere and sends nothing.
    let built = wrangler(&host)
        .args(["deploy", "--dry-run", "--outdir"])
        .arg(out.path())
        .env(FEATURES.0, FEATURES.1)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "building the worker failed:\n{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );
}

impl Worker {
    pub(crate) fn start(github: &str, app_key_pem: &str, vapid_pem: &str) -> Worker {
        let host = Path::new(env!("CARGO_MANIFEST_DIR")).join("../host");
        let state = State::new();
        if let Some(why) = &state.on_disk {
            eprintln!("the worker's state is on disk, where a slow sync holds it up: {why}");
        }
        let logs = tempfile::Builder::new()
            .prefix("fearlezz-host-tests-log-")
            .tempdir()
            .unwrap();
        let persist = state.folder.path().to_str().unwrap().to_owned();
        let migrated = wrangler(&host)
            .args([
                "d1",
                "migrations",
                "apply",
                "DB",
                "--local",
                "--persist-to",
                &persist,
            ])
            .output()
            .unwrap();
        assert!(
            migrated.status.success(),
            "applying the D1 migrations failed:\n{}{}",
            String::from_utf8_lossy(&migrated.stdout),
            String::from_utf8_lossy(&migrated.stderr)
        );

        let port = free_port();
        let url = format!("http://127.0.0.1:{port}");
        let files = format!("http://localhost:{port}");
        let vars = [
            ("APP_ORIGIN", url.clone()),
            ("FILES_ORIGIN", files.clone()),
            ("AUDIENCE", AUDIENCE.to_owned()),
            ("OIDC_ISSUER", ISSUER.to_owned()),
            ("OIDC_JWKS", format!("{github}/.well-known/jwks")),
            ("GITHUB_API", github.to_owned()),
            ("GITHUB_WEB", github.to_owned()),
            ("GITHUB_CLIENT_ID", crate::github::CLIENT_ID.to_owned()),
            ("INSTALL_URL", INSTALL_URL.to_owned()),
            (
                "GITHUB_CLIENT_SECRET",
                crate::github::CLIENT_SECRET.to_owned(),
            ),
            ("GITHUB_APP_KEY", app_key_pem.to_owned()),
            ("SIGNING_KEY", SIGNING_KEY.to_owned()),
            ("WEBHOOK_SECRET", WEBHOOK_SECRET.to_owned()),
            ("VAPID_KEY", vapid_pem.to_owned()),
            ("CLI_MINIMUM", CLI_MINIMUM.to_owned()),
            ("SHOWCASE_REPOSITORY", "owner/showcase".to_owned()),
        ];
        let mut cmd = wrangler(&host);
        cmd.args([
            "dev",
            "--local",
            "--ip",
            "127.0.0.1",
            "--persist-to",
            &persist,
        ])
        .args(["--port", &port.to_string()])
        .args(["--inspector-port", &free_port().to_string()])
        // The config routes both production domains to the worker, and wrangler dev would
        // otherwise show every request as the first one, folding the files origin into the app.
        .arg("--infer-origin-from-routes=false")
        // The schedule runs when a test asks `/__scheduled`, not by the clock.
        .arg("--test-scheduled")
        .env(FEATURES.0, FEATURES.1);
        for (name, value) in vars {
            cmd.arg("--var").arg(format!("{name}:{value}"));
        }
        let log = std::fs::File::create(logs.path().join("wrangler.log")).unwrap();
        let child = cmd
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        let worker = Worker {
            url,
            files,
            child: Mutex::new(Some(child)),
            state,
            logs,
        };
        worker.wait_ready();
        worker
    }

    /// Waits for the first answer; the first run builds the worker, which takes a while.
    fn wait_ready(&self) {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(600) {
            if crate::agent().get(&format!("{}/", self.url)).call().is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        self.stop();
        panic!(
            "wrangler dev did not answer within 10 minutes:\n{}",
            self.log()
        );
    }

    /// Runs one SQL statement on the worker's local D1, for a record no call can make yet,
    /// through the worker's own binding (`test-hooks`): the worker stays the database's one
    /// writer.
    pub fn sql(&self, statement: &str) {
        let answer = crate::agent()
            .post(&format!("{}/__test/sql", self.url))
            .send(statement)
            .unwrap();
        let status = answer.status().as_u16();
        let said = answer.into_body().read_to_string().unwrap_or_default();
        assert_eq!(status, 204, "{statement} failed: {said}");
    }

    /// How many rows the database keeps for run `run`, over every table with a `run` column
    /// (`test-hooks`).
    pub(crate) fn rows(&self, run: &str) -> u64 {
        let answer = crate::agent()
            .post(&format!("{}/__test/rows", self.url))
            .send(run)
            .unwrap();
        let status = answer.status().as_u16();
        let said = answer.into_body().read_to_string().unwrap_or_default();
        assert_eq!(status, 200, "counting the rows of {run} failed: {said}");
        let counted: serde_json::Value = serde_json::from_str(&said).unwrap();
        counted["rows"].as_u64().unwrap()
    }

    /// The rows of one SQL query on the worker's local D1, as JSON objects (`test-hooks`).
    pub(crate) fn query(&self, statement: &str) -> Vec<serde_json::Value> {
        let answer = crate::agent()
            .post(&format!("{}/__test/query", self.url))
            .send(statement)
            .unwrap();
        let status = answer.status().as_u16();
        let said = answer.into_body().read_to_string().unwrap_or_default();
        assert_eq!(status, 200, "{statement} failed: {said}");
        serde_json::from_str(&said).unwrap()
    }

    pub fn log(&self) -> String {
        match std::fs::read(self.logs.path().join("wrangler.log")) {
            Ok(log) => String::from_utf8_lossy(&log).into_owned(),
            Err(error) => format!("its log cannot be read: {error}"),
        }
    }

    /// Stops wrangler and the workerd it runs, which share its process group.
    pub fn stop(&self) {
        let Some(mut child) = self.child.lock().unwrap().take() else {
            return;
        };
        end_group(&mut child, SHUTDOWN);
    }

    /// Deletes what the stopped worker kept, but for its log when a test `failed`: the world that
    /// holds it is never dropped.
    pub(crate) fn clear(&self, failed: bool) {
        let folders = [self.state.folder.path(), self.logs.path()];
        for folder in &folders[..if failed { 1 } else { 2 }] {
            if let Err(error) = std::fs::remove_dir_all(folder) {
                eprintln!("{} stays: {error}", folder.display());
            }
        }
        if failed {
            eprintln!("wrangler's log is kept in {}", self.logs.path().display());
        }
    }
}

/// Only a world that could not start drops its worker. It is stopped here when nothing did so
/// before, and its log is kept.
impl Drop for Worker {
    fn drop(&mut self) {
        self.stop();
        self.logs.disable_cleanup(true);
        eprintln!("wrangler's log is kept in {}", self.logs.path().display());
    }
}

/// How long the worker gets to end by itself.
const SHUTDOWN: Duration = Duration::from_secs(10);

/// Ends the process group `leader` leads and returns once none of it is left, so nothing still
/// writes what is deleted next. What has not ended after `patience` is killed, and of that only
/// the leader is waited for.
fn end_group(leader: &mut Child, patience: Duration) {
    let group = format!("-{}", leader.id());
    let signal = |name: &str| {
        Command::new("kill")
            .args([name, &group])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    };
    let started = Instant::now();
    signal("-TERM");
    // The leader counts as part of its group until it is waited for.
    while matches!(leader.try_wait(), Ok(None)) || signal("-0") {
        if started.elapsed() > patience {
            signal("-KILL");
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    if let Err(error) = leader.wait() {
        eprintln!("the worker could not be waited for: {error}");
    }
}

fn wrangler(host: &Path) -> Command {
    let mut cmd = Command::new("wrangler");
    cmd.current_dir(host)
        .env("WRANGLER_SEND_METRICS", "false")
        .env("CI", "true")
        .stdin(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        cmd.process_group(0);
    }
    cmd
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// The worker syncs its database on every commit, on the one thread that also serves requests and
/// reads GitHub's answers, so where the machine has memory to keep files in, its state lies there.
#[cfg(target_os = "linux")]
pub(crate) fn the_workers_state_lies_in_memory() {
    let state = &crate::world().worker.state;
    // Said when the worker started.
    if state.on_disk.is_some() {
        return;
    }
    let state = state.folder.path();
    let said = Command::new("stat")
        .args(["--file-system", "--format=%T"])
        .arg(state)
        .output()
        .unwrap();
    assert!(said.status.success(), "stat failed: {said:?}");
    assert_eq!(
        String::from_utf8_lossy(&said.stdout).trim(),
        "tmpfs",
        "the worker's state is on a disk, at {}",
        state.display()
    );
}

#[cfg(unix)]
pub(crate) fn stopping_waits_for_every_process_of_the_worker() {
    use std::io::{BufRead as _, BufReader};
    use std::os::unix::process::CommandExt as _;
    // Says when it is ready for the signal.
    let start = |script: &str| {
        let mut leader = Command::new("sh")
            .args(["-c", script])
            .process_group(0)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut ready = String::new();
        BufReader::new(leader.stdout.take().unwrap())
            .read_line(&mut ready)
            .unwrap();
        leader
    };
    let folder = tempfile::tempdir().unwrap();
    let written = folder.path().join("written");
    // Its child writes a file a second after the leader ended.
    let mut leader = start(&format!(
        "(trap '' TERM; echo ready; sleep 1; echo late > '{}') & wait",
        written.display()
    ));
    end_group(&mut leader, Duration::from_secs(30));
    assert!(written.exists(), "a process of the group still ran");

    // One that never ends by itself.
    let mut leader = start("trap '' TERM; echo ready; sleep 600");
    let asked = Instant::now();
    end_group(&mut leader, Duration::from_millis(200));
    assert!(
        asked.elapsed() < Duration::from_secs(60),
        "a process that ignores the signal was waited for"
    );
}
