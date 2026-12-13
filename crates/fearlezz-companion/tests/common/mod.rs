//! A machine of its own for each test: a temporary home, config and state folder, a git
//! repository whose `origin` is on GitHub, and a fake proof host.

#![cfg(test)]
#![allow(dead_code, reason = "each test file uses part of it")]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tempfile::TempDir;

/// A temporary machine.
pub(crate) struct Machine {
    pub(crate) dir: TempDir,
}

impl Machine {
    pub(crate) fn new() -> Machine {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["home", "config", "state"] {
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        Machine { dir }
    }

    pub(crate) fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    pub(crate) fn state(&self) -> PathBuf {
        self.dir.path().join("state/fearlezz/companion")
    }

    /// The companion with only this machine's folders and PATH in its environment.
    pub(crate) fn cmd(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_fearlezz-companion"));
        cmd.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .env("HOME", self.home())
            .env("XDG_CONFIG_HOME", self.dir.path().join("config"))
            .env("XDG_STATE_HOME", self.dir.path().join("state"))
            .stdin(Stdio::null());
        cmd
    }

    /// Runs `fearlezz-companion hook <agent>` with `payload` on stdin.
    pub(crate) fn hook_raw(&self, agent: &str, payload: &[u8]) -> Output {
        self.hook_with(agent, payload, |_| {})
    }

    pub(crate) fn hook_with(
        &self,
        agent: &str,
        payload: &[u8],
        tune: impl FnOnce(&mut Command),
    ) -> Output {
        let mut cmd = self.cmd();
        cmd.args(["hook", agent])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        tune(&mut cmd);
        let mut child = cmd.spawn().unwrap();
        child.stdin.take().unwrap().write_all(payload).unwrap();
        child.wait_with_output().unwrap()
    }

    /// Runs a hook and asserts it said nothing and exited 0, as every hook must.
    pub(crate) fn hook(&self, agent: &str, payload: &Value) {
        let out = self.hook_raw(agent, payload.to_string().as_bytes());
        assert_quiet(&out);
    }

    /// The journal's lines, as JSON.
    pub(crate) fn journal(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(self.state().join("journal.jsonl")).unwrap_or_default();
        text.lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    pub(crate) fn journal_text(&self) -> String {
        std::fs::read_to_string(self.state().join("journal.jsonl")).unwrap_or_default()
    }

    /// Signs the proving CLI in to `host` with `token`.
    pub(crate) fn sign_in(&self, host: &str, token: &str) {
        let file = self.dir.path().join("config/fearlezz/logins.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let logins = json!({ host: { "login": "octo", "token": token } });
        std::fs::write(file, logins.to_string()).unwrap();
    }

    /// A git repository in a folder named `widgets-worktree` on branch `feat/x` whose
    /// `origin` is `remote`.
    pub(crate) fn repo(&self, remote: &str) -> PathBuf {
        let repo = self.dir.path().join("work/widgets-worktree");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "feat/x"]);
        git(&repo, &["remote", "add", "origin", remote]);
        repo
    }
}

pub(crate) fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("HOME", dir)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

pub(crate) fn assert_quiet(out: &Output) {
    assert!(out.status.success(), "exit {:?}", out.status);
    assert!(
        out.stdout.is_empty(),
        "stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        out.stderr.is_empty(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// One request the fake host received.
#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

impl Request {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub(crate) fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

type Socket = tungstenite::WebSocket<std::net::TcpStream>;

/// A proof host on a local port that answers each request with the next status of its plan
/// (200 once the plan is spent), rejects with 422 a batch holding a signal of a session it was
/// told to reject, and keeps what it received. It takes the companion's socket, greets it with
/// `greeting` (what holds now) and sends it what a test pushes; or, told to, answers the socket
/// as an older host would.
pub(crate) struct Host {
    pub(crate) url: String,
    pub(crate) received: Arc<Mutex<Vec<Request>>>,
    pub(crate) plan: Arc<Mutex<Vec<u16>>>,
    pub(crate) rejected: Arc<Mutex<Option<String>>>,
    sockets: Arc<Mutex<Vec<Socket>>>,
    greeting: Arc<Mutex<Value>>,
    no_socket: Arc<Mutex<Option<u16>>>,
}

/// What a space greets a socket with when nothing holds.
pub(crate) fn nothing_holds() -> Value {
    json!({ "kind": "now", "full_send": [], "answers": [], "status": [] })
}

impl Host {
    pub(crate) fn start() -> Host {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let received = Arc::new(Mutex::new(Vec::new()));
        let plan: Arc<Mutex<Vec<u16>>> = Arc::new(Mutex::new(Vec::new()));
        let rejected: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let sockets: Arc<Mutex<Vec<Socket>>> = Arc::default();
        let greeting = Arc::new(Mutex::new(nothing_holds()));
        let no_socket: Arc<Mutex<Option<u16>>> = Arc::default();
        let (r, p, x) = (
            Arc::clone(&received),
            Arc::clone(&plan),
            Arc::clone(&rejected),
        );
        let (so, g, ns) = (
            Arc::clone(&sockets),
            Arc::clone(&greeting),
            Arc::clone(&no_socket),
        );
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let mut parts = line.split_whitespace();
                let method = parts.next().unwrap_or_default().to_owned();
                let path = parts.next().unwrap_or_default().to_owned();
                let mut headers = Vec::new();
                loop {
                    let mut h = String::new();
                    reader.read_line(&mut h).unwrap();
                    let h = h.trim_end();
                    if h.is_empty() {
                        break;
                    }
                    let (n, v) = h.split_once(':').unwrap();
                    headers.push((n.trim().to_owned(), v.trim().to_owned()));
                }
                let len = headers
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
                    .map_or(0, |(_, v)| v.parse().unwrap());
                let upgrade = headers.iter().any(|(n, v)| {
                    n.eq_ignore_ascii_case("upgrade") && v.eq_ignore_ascii_case("websocket")
                });
                if upgrade {
                    let key = headers
                        .iter()
                        .find(|(n, _)| n.eq_ignore_ascii_case("sec-websocket-key"))
                        .map(|(_, v)| v.clone())
                        .unwrap_or_default();
                    r.lock().unwrap().push(Request {
                        method,
                        path,
                        headers,
                        body: Vec::new(),
                    });
                    if let Some(status) = *ns.lock().unwrap() {
                        drop(write!(
                            stream,
                            "HTTP/1.1 {status} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        ));
                        continue;
                    }
                    let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
                    drop(write!(
                        stream,
                        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
                    ));
                    let mut socket = tungstenite::WebSocket::from_raw_socket(
                        stream,
                        tungstenite::protocol::Role::Server,
                        None,
                    );
                    let hello = g.lock().unwrap().to_string();
                    drop(socket.send(tungstenite::Message::text(hello)));
                    so.lock().unwrap().push(socket);
                    continue;
                }
                let mut body = vec![0; len];
                reader.read_exact(&mut body).unwrap();
                let request = Request {
                    method,
                    path,
                    headers,
                    body,
                };
                let bad = x.lock().unwrap().clone().is_some_and(|id| {
                    request.json()["signals"]
                        .as_array()
                        .is_some_and(|ss| ss.iter().any(|s| s["session"]["id"] == id.as_str()))
                });
                let status = {
                    let mut plan = p.lock().unwrap();
                    if bad {
                        422
                    } else if plan.is_empty() {
                        200
                    } else {
                        plan.remove(0)
                    }
                };
                let answer = if status == 200 {
                    let n = request.json()["signals"].as_array().map_or(0, Vec::len);
                    json!({ "new": n, "known": 0 }).to_string()
                } else {
                    json!({ "error": "planned" }).to_string()
                };
                r.lock().unwrap().push(request);
                drop(write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                    answer.len()
                ));
            }
        });
        Host {
            url,
            received,
            plan,
            rejected,
            sockets,
            greeting,
            no_socket,
        }
    }

    /// What the host greets each new socket with.
    pub(crate) fn greet(&self, now: Value) {
        *self.greeting.lock().unwrap() = now;
    }

    /// Answers the companion's socket with `status`, as a host from before the socket does.
    pub(crate) fn refuse_sockets(&self, status: u16) {
        *self.no_socket.lock().unwrap() = Some(status);
    }

    /// Sends `message` down every open socket; how many took it.
    pub(crate) fn push(&self, message: &Value) -> usize {
        let mut sockets = self.sockets.lock().unwrap();
        sockets.retain_mut(|s| {
            s.send(tungstenite::Message::text(message.to_string()))
                .is_ok()
        });
        sockets.len()
    }

    /// Waits until a socket is open, up to `secs` seconds.
    pub(crate) fn wait_for_socket(&self, secs: u64) -> bool {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        while std::time::Instant::now() < end {
            if !self.sockets.lock().unwrap().is_empty() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    /// The requests that opened a socket.
    pub(crate) fn socket_requests(&self) -> Vec<Request> {
        self.requests()
            .into_iter()
            .filter(|r| r.header("upgrade").is_some())
            .collect()
    }

    pub(crate) fn answer(&self, statuses: &[u16]) {
        self.plan.lock().unwrap().extend_from_slice(statuses);
    }

    pub(crate) fn reject_session(&self, id: &str) {
        *self.rejected.lock().unwrap() = Some(id.to_owned());
    }

    /// The requests that sent signals, and those that opened a socket.
    pub(crate) fn requests(&self) -> Vec<Request> {
        self.received.lock().unwrap().clone()
    }

    /// The requests that sent signals.
    pub(crate) fn posts(&self) -> Vec<Request> {
        self.requests()
            .into_iter()
            .filter(|r| r.method == "POST")
            .collect()
    }
}
