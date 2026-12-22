//! The running app behind the gate: a request the gate let through goes to the app's own address
//! and its answer comes back, byte for byte but for the heads. So the app needs nothing of
//! Fearlezz, and its sockets, streams and uploads work as they do at its own address.

use std::io::{Read as _, Write as _};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs as _};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

use super::{COOKIE, HEAD, Reply, Request};

/// How long the app may take to accept a connection.
const CONNECT: Duration = Duration::from_secs(2);
/// How long a browser may stop reading, as with a film it paused, before it is let go: it opens
/// few connections at once, and the person's answer needs one.
const STALLED: Duration = Duration::from_secs(300);
/// How long the app may take to begin its answer: a dev server builds a page when it is asked.
const ANSWER: Duration = Duration::from_secs(300);

/// The address of an app that runs on this machine, `http://<host and port><path>`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub(crate) struct Address {
    /// Its host and port, as a browser names them.
    host: String,
    /// The page to open first, with its query and fragment.
    pub path: String,
}

impl std::fmt::Display for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "http://{}{}", self.host, self.path)
    }
}

impl From<Address> for String {
    fn from(address: Address) -> String {
        address.to_string()
    }
}

impl TryFrom<String> for Address {
    type Error = anyhow::Error;

    fn try_from(text: String) -> Result<Address> {
        let rest = text.strip_prefix("http://").unwrap_or_default();
        let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
        let plain = |c: char| c.is_ascii_graphic() && c != '@' && c != '\\';
        if host.is_empty() || !host.chars().all(plain) || path.contains(char::is_control) {
            bail!(
                "{text} is no address of an app to show: give one such as \
                 http://localhost:5173/page"
            );
        }
        let slash = if path.starts_with('/') { "" } else { "/" };
        Ok(Address {
            host: host.to_owned(),
            path: format!("{slash}{path}"),
        })
    }
}

impl Address {
    /// Connects to the app, looking its name up each time: only this machine's own addresses
    /// count, whatever a name says by then.
    pub(crate) fn connect(&self) -> Result<TcpStream> {
        let named = self
            .host
            .to_socket_addrs()
            .or_else(|_| (self.host.as_str(), 80).to_socket_addrs())
            .with_context(|| format!("looking up {}", self.host))?;
        let own: Vec<SocketAddr> = named.filter(|a| a.ip().is_loopback()).collect();
        if own.is_empty() {
            bail!("{self} is not on this machine, and only an app that runs here can be shown");
        }
        own.iter()
            .find_map(|a| TcpStream::connect_timeout(a, CONNECT).ok())
            .with_context(|| format!("nothing answers at {self}; start the app first"))
    }

    /// Passes `request`, whose body is still coming from `browser`, to the app over `app`, and
    /// its answer back.
    pub(super) fn pass(
        &self,
        request: &Request,
        browser: &TcpStream,
        app: &TcpStream,
    ) -> Result<()> {
        browser.set_read_timeout(None)?;
        app.set_read_timeout(Some(ANSWER))?;
        let gate = request
            .headers("host")
            .next()
            .unwrap_or_default()
            .to_owned();
        let mut to_app = app.try_clone()?;
        to_app.write_all(self.asks(request, &gate).as_bytes())?;
        to_app.write_all(&request.rest)?;
        // The body goes up while the answer comes down, as a socket needs. Either side that ends
        // closes both, which ends the other one's copy.
        let mut from_browser = browser.try_clone()?;
        std::thread::scope(|both| {
            both.spawn(move || {
                drop(std::io::copy(&mut from_browser, &mut to_app));
                drop(to_app.shutdown(Shutdown::Both));
            });
            let answered = self.answers(&gate, browser, app);
            drop(app.shutdown(Shutdown::Both));
            drop(browser.shutdown(Shutdown::Both));
            answered
        })
    }

    /// The head of `request` as the app would get it at its own address. The cookies of gates,
    /// which a browser sends to every port of this machine, stay here.
    fn asks(&self, request: &Request, gate: &str) -> String {
        let mut head = format!(
            "{} {} HTTP/1.1\r\nHost: {}\r\n",
            request.method, request.path, self.host
        );
        let mut upgrades = false;
        for (name, value) in &request.headers {
            let value = match name.as_str() {
                "host" | "connection" | "keep-alive" | "proxy-connection" | "expect"
                | "forwarded" => continue,
                name if name.starts_with("x-forwarded-") => continue,
                "cookie" => {
                    let others: Vec<&str> = value
                        .split(';')
                        .map(str::trim)
                        .filter(|c| !c.starts_with(COOKIE))
                        .collect();
                    if others.is_empty() {
                        continue;
                    }
                    others.join("; ")
                }
                "origin" | "referer" => match after_host(value, gate) {
                    Some(path) => format!("http://{}{path}", self.host),
                    None => value.clone(),
                },
                _ => value.clone(),
            };
            upgrades |= name == "upgrade";
            line(&mut head, name, &value);
        }
        // One request a connection, so each one passes the gate.
        line(
            &mut head,
            "Connection",
            if upgrades { "Upgrade" } else { "close" },
        );
        head.push_str("\r\n");
        head
    }

    /// Passes the app's answer to the browser, or says why there is none.
    fn answers(&self, gate: &str, mut browser: &TcpStream, mut app: &TcpStream) -> Result<()> {
        let begin = match self.begins(gate, app) {
            Ok(begin) => begin,
            Err(e) => return Reply::away(&e).write(&mut browser),
        };
        browser.write_all(&begin)?;
        // An event stream or a socket may be quiet for hours, and a film's reader stop for a while.
        app.set_read_timeout(None)?;
        browser.set_write_timeout(Some(STALLED))?;
        // A browser that left ends the copy, which is no failure.
        drop(std::io::copy(&mut app, &mut browser));
        Ok(())
    }

    /// Reads the app's answer up to its head, and gives that as the browser gets it with what
    /// came after it.
    fn begins(&self, gate: &str, mut app: &TcpStream) -> Result<Vec<u8>> {
        let mut read = Vec::new();
        let mut chunk = [0; 16 * 1024];
        loop {
            let mut headers = [httparse::EMPTY_HEADER; 128];
            let mut answer = httparse::Response::new(&mut headers);
            if let httparse::Status::Complete(end) =
                answer.parse(&read).context("the app's answer is no HTTP")?
            {
                let status = answer.code.unwrap_or_default();
                // A word before the answer, such as "continue", which the browser did not ask.
                if !(100..200).contains(&status) || status == 101 {
                    let mut begin = self.shown(gate, status, &answer);
                    begin.extend_from_slice(read.get(end..).unwrap_or_default());
                    return Ok(begin);
                }
                read.drain(..end);
                continue;
            }
            if read.len() > HEAD {
                bail!("the app's answer has a head over {HEAD} bytes");
            }
            let n = app.read(&mut chunk).context("reading the app's answer")?;
            if n == 0 {
                bail!("the app hung up without an answer");
            }
            read.extend_from_slice(chunk.get(..n).unwrap_or_default());
        }
    }

    /// The head of the app's `answer` as the gate's page needs it: shown in the gate's frame and
    /// in no other, and never sending the person to the app's own address.
    fn shown(&self, gate: &str, status: u16, answer: &httparse::Response<'_, '_>) -> Vec<u8> {
        let mut head = format!(
            "HTTP/1.1 {status} {}\r\n",
            answer.reason.unwrap_or_default()
        )
        .into_bytes();
        let mut put = |name: &str, value: &[u8]| {
            head.extend_from_slice(name.as_bytes());
            head.extend_from_slice(b": ");
            head.extend_from_slice(value);
            head.extend_from_slice(b"\r\n");
        };
        for header in answer.headers.iter() {
            let text = String::from_utf8_lossy(header.value);
            match header.name.to_ascii_lowercase().as_str() {
                "connection" | "keep-alive" | "x-frame-options" => {}
                "content-security-policy" => {
                    let others: Vec<&str> = text
                        .split(';')
                        .map(str::trim)
                        .filter(|d| !d.to_ascii_lowercase().starts_with("frame-ancestors"))
                        .filter(|d| !d.is_empty())
                        .collect();
                    if !others.is_empty() {
                        put(header.name, others.join("; ").as_bytes());
                    }
                }
                "location" => {
                    let path = after_host(&text, &self.host).or_else(|| after_host(&text, gate));
                    let path = path.map(|p| if p.is_empty() { "/" } else { p });
                    put(header.name, path.map_or(header.value, str::as_bytes));
                }
                _ => put(header.name, header.value),
            }
        }
        if status == 101 {
            put("Connection", b"Upgrade");
        } else {
            put("Content-Security-Policy", b"frame-ancestors 'self'");
            put("Connection", b"close");
        }
        head.extend_from_slice(b"\r\n");
        head
    }
}

/// What follows `host` in `url`, when it names that host.
fn after_host<'a>(url: &'a str, host: &str) -> Option<&'a str> {
    let rest = url.split_once("://")?.1.strip_prefix(host)?;
    (rest.is_empty() || rest.starts_with(['/', '?', '#'])).then_some(rest)
}

fn line(head: &mut String, name: &str, value: &str) {
    head.extend([name, ": ", value, "\r\n"]);
}
