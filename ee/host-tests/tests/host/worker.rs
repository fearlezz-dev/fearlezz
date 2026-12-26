//! The proof host under `wrangler dev --local`: built by wrangler's build command, with its D1
//! migrations applied and every setting passed as `--var`, against the fake GitHub. One runs
//! for all the tests and is stopped after the last.

use std::net::TcpListener;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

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
    child: Mutex<Child>,
    state: tempfile::TempDir,
}

impl Worker {
    pub(crate) fn start(github: &str, app_key_pem: &str, vapid_pem: &str) -> Worker {
        let host = Path::new(env!("CARGO_MANIFEST_DIR")).join("../host");
        let state = state_dir();
        let persist = state.path().to_str().unwrap().to_owned();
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
        // The routes only tests have, as `/__test/sql`.
        .env("HOST_FEATURES", "test-hooks");
        for (name, value) in vars {
            cmd.arg("--var").arg(format!("{name}:{value}"));
        }
        let log = std::fs::File::create(state.path().join("wrangler.log")).unwrap();
        let child = cmd
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .unwrap();
        let worker = Worker {
            url,
            files,
            child: Mutex::new(child),
            state,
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
        std::fs::read_to_string(self.state.path().join("wrangler.log")).unwrap_or_default()
    }

    /// Stops wrangler and the workerd it runs, which share its process group.
    pub fn stop(&self) {
        let mut child = self.child.lock().unwrap();
        let _ = Command::new("kill")
            .args(["-TERM", &format!("-{}", child.id())])
            .status();
        let _ = child.wait();
    }

    /// Deletes the stopped worker's state, about 100 MB which would stay in memory: the world
    /// that holds it is never dropped.
    pub(crate) fn clear(&self) {
        if let Err(error) = std::fs::remove_dir_all(self.state.path()) {
            eprintln!(
                "the worker's state stays at {}: {error}",
                self.state.path().display()
            );
        }
    }
}

/// A folder for the worker's state, in memory where the machine has such a place. On a disk that
/// other work keeps busy one sync can take longer than the 10 seconds the host gives GitHub, and
/// nothing the worker serves moves on meanwhile. The state only has to outlive this run, so it
/// loses nothing by never reaching a disk.
fn state_dir() -> tempfile::TempDir {
    let memory = Path::new("/dev/shm");
    if memory.is_dir() {
        tempfile::tempdir_in(memory).unwrap()
    } else {
        tempfile::tempdir().unwrap()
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
/// reads GitHub's answers, so its state must lie where a sync has no disk to wait for.
#[cfg(target_os = "linux")]
pub(crate) fn the_worker_never_waits_for_a_disk() {
    let state = crate::world().worker.state.path();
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
