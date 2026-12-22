//! The gate: a small server of one journal's newest question, which a person opens with a link
//! to look, point at what is wrong, or say yes. It listens on this machine only, and nothing
//! but the page that asks for the link answers without it: the link holds a secret, lets one
//! browser in, and is then replaced by a new one. Another origin cannot answer for the person,
//! since each write must come from the gate's own pages.
//!
//! `fearlezz say ask --show` starts it apart, as `fearlezz setup gate <journal>`; one runs per
//! journal, held by a lease. It reads the question from the journal on each request and appends
//! what the person says there, so it keeps nothing of its own but who it let in. It ends once
//! the question is answered or gone.

use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use fearlezz_proof::notes::Region;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::journal::{Event, Journal};
use crate::lease::{Lease, Mode};
use crate::question::{Picture, Pointed, Question, Questions, folder, note_picture};

/// The most a request's head may be.
const HEAD: usize = 64 * 1024;
/// The most words a note may hold, in bytes, and its request.
const WORDS: usize = 16 * 1024;
/// The most a note's picture may be.
const PICTURE: usize = 32 * 1024 * 1024;
/// How long a browser may take over a request's head, and then over the rest: a picture may
/// come over a slow connection.
const HEAD_TIME: Duration = Duration::from_secs(20);
const BODY_TIME: Duration = Duration::from_secs(120);
/// The most browsers and other programs that are answered at once; one more is hung up on.
const AT_ONCE: usize = 64;
/// How long an answered question stays open, so its page can say what happened.
const GOODBYE: i64 = 60;
/// How long `say ask` waits for the gate to listen; a busy machine starts it slowly.
const START: Duration = Duration::from_secs(20);

const PAGE: &str = include_str!("gate/page.html");
const POINT: &str = include_str!("gate/point.js");

/// Where the gate is and what opens it, kept beside the journal for the person's own user only.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Link {
    pub port: u16,
    /// The gate's process, for whoever must end one by hand.
    pid: u32,
    /// How many browsers used a link of it.
    pub browsers: usize,
    secret: String,
}

/// Says how many browsers a gate let in, which only the person can hold against how many they
/// opened.
pub(crate) fn let_in(browsers: usize) -> String {
    let count = fearlezz_proof::plural(browsers, "browser");
    let more = if browsers > 1 {
        "; if the developer opened fewer, someone else has a link"
    } else {
        ""
    };
    format!("  let in so far: {count}{more}")
}

/// By address: a browser may ask for `localhost` on another address first, where another
/// program could listen and read the secret.
impl std::fmt::Display for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "http://127.0.0.1:{}/__fearlezz/open/{}",
            self.port, self.secret
        )
    }
}

fn link_file(folder: &Path) -> PathBuf {
    folder.join("gate.json")
}

fn lock_file(folder: &Path) -> PathBuf {
    folder.join("gate.lock")
}

/// `bytes` random bytes from the system, as hex.
pub(crate) fn secret(bytes: usize) -> Result<String> {
    let mut random = vec![0; bytes];
    getrandom::fill(&mut random).context("reading random bytes from the system")?;
    Ok(hex::encode(random))
}

/// The link of the gate that serves `journal`, when one runs.
pub(crate) fn link(journal: &Journal) -> Option<Link> {
    let folder = folder(journal).ok()?;
    if !Lease::held(&lock_file(&folder)) {
        return None;
    }
    let link: Link =
        serde_json::from_str(&std::fs::read_to_string(link_file(&folder)).ok()?).ok()?;
    // A gate that was killed left its file for the next one to replace.
    TcpStream::connect((Ipv4Addr::LOCALHOST, link.port))
        .is_ok()
        .then_some(link)
}

/// The link of `journal`'s gate, starting it when none runs.
pub(crate) fn open(journal: &Journal) -> Result<Link> {
    let folder = folder(journal)?;
    let log = folder.join("gate.log");
    let clock = Instant::now();
    let mut started: Option<std::process::Child> = None;
    loop {
        if let Some(link) = link(journal) {
            return Ok(link);
        }
        // One that is ending holds its lease for a moment more, and then makes way.
        let ended = match &mut started {
            Some(child) => match child.try_wait()? {
                Some(status) if !status.success() => {
                    bail!(
                        "the gate that shows the question ended ({status}): {}",
                        std::fs::read_to_string(&log).unwrap_or_default().trim()
                    );
                }
                status => status.is_some(),
            },
            None => true,
        };
        if ended && !Lease::held(&lock_file(&folder)) {
            started = Some(start(&journal.name, &log)?);
        }
        if clock.elapsed() > START {
            bail!(
                "the gate that shows the question did not start; its log is {}",
                log.display()
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Starts the gate of the journal `name` apart from this process, so it outlives it.
fn start(name: &str, log: &Path) -> Result<std::process::Child> {
    let mut command = Command::new(std::env::current_exe().context("finding this Fearlezz")?);
    command
        .args(["setup", "gate", name])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(std::fs::File::create(log).with_context(|| format!("writing {}", log.display()))?);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command.spawn().context("starting the gate")
}

/// `fearlezz setup gate <journal>`: serves the journal's newest question until it is over.
pub(crate) fn serve(common: &Path, name: &str) -> Result<()> {
    let folder = folder(&Journal::open(common, name)?)?;
    // Another gate already serves this journal.
    let Some(_lease) = Lease::try_take(&lock_file(&folder), Mode::Only)? else {
        return Ok(());
    };
    crate::files::remove_if_exists(&link_file(&folder))?;
    // A browser that hangs up is an error to read, not the end of the gate. The other commands
    // end when their reader does.
    // SAFETY: ignoring a signal installs no handler, and no other thread runs yet.
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
    let listener =
        TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).context("listening on this machine")?;
    let gate = Arc::new(Gate {
        common: common.to_path_buf(),
        name: name.to_owned(),
        port: listener.local_addr()?.port(),
        folder,
        doors: Mutex::new(Doors {
            secret: secret(32)?,
            browsers: Vec::new(),
        }),
    });
    gate.publish()?;
    let served = Arc::clone(&gate);
    std::thread::spawn(move || listen(&listener, &served));
    loop {
        std::thread::sleep(Duration::from_secs(1));
        // Its folder went with the work.
        if !link_file(&gate.folder).exists() {
            return Ok(());
        }
        if gate.over()? {
            crate::files::remove_if_exists(&link_file(&gate.folder))?;
            // A question asked since would have found the link still there, so look again.
            if gate.over()? {
                return Ok(());
            }
            gate.publish()?;
        }
    }
}

/// Answers each connection on a thread of its own, for as long as the process lives.
fn listen(listener: &TcpListener, gate: &Arc<Gate>) -> ! {
    // Each thread holds one count until it ends, however it ends.
    let busy = Arc::new(());
    loop {
        let Ok((stream, _)) = listener.accept() else {
            // Out of files, most likely: they come back as connections end.
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        if Arc::strong_count(&busy) > AT_ONCE {
            continue;
        }
        let (gate, count) = (Arc::clone(gate), Arc::clone(&busy));
        let answered = std::thread::Builder::new().spawn(move || {
            // A browser that hangs up halfway is no failure of the gate.
            if let Err(e) = gate.answer(stream) {
                eprintln!("{e:#}");
            }
            drop(count);
        });
        if let Err(e) = answered {
            eprintln!("answering a connection: {e}");
        }
    }
}

/// Who may come in.
struct Doors {
    /// What the current link holds; replaced once a browser used it.
    secret: String,
    /// The cookie of each browser let in.
    browsers: Vec<String>,
}

struct Gate {
    common: PathBuf,
    name: String,
    port: u16,
    folder: PathBuf,
    doors: Mutex<Doors>,
}

/// What a page says of the question it was made on.
#[derive(Deserialize)]
struct Said {
    question: String,
}

/// A note as the page sends it.
#[derive(Deserialize)]
struct Noted {
    question: String,
    words: String,
    region: Region,
}

impl Gate {
    fn questions(&self) -> Result<Questions> {
        Ok(Questions::of(
            &Journal::open(&self.common, &self.name)?.entries,
        ))
    }

    /// Whether nothing is left to serve.
    fn over(&self) -> Result<bool> {
        let now = Timestamp::now();
        Ok(match self.questions()?.newest() {
            None => true,
            Some(q) => match q.yes.map(|(at, _)| at) {
                Some(at) => now.as_second() - at.as_second() > GOODBYE,
                None => !q.is_open(now),
            },
        })
    }

    /// Writes the current link beside the journal. The file is its user's alone.
    fn publish(&self) -> Result<()> {
        let (secret, browsers) = {
            let doors = self.doors();
            (doors.secret.clone(), doors.browsers.len())
        };
        let link = Link {
            port: self.port,
            pid: std::process::id(),
            browsers,
            secret,
        };
        crate::files::write_atomic(&link_file(&self.folder), serde_json::to_string(&link)?)
    }

    fn doors(&self) -> std::sync::MutexGuard<'_, Doors> {
        self.doors.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The cookie's name holds the port, since a browser sends localhost's cookies to every
    /// port of it.
    fn cookie(&self) -> String {
        format!("fearlezz_gate_{}", self.port)
    }

    fn knows(&self, request: &Request) -> bool {
        let name = self.cookie();
        let doors = self.doors();
        request
            .headers("cookie")
            .flat_map(|cookies| cookies.split(';'))
            .filter_map(|cookie| cookie.trim().split_once('='))
            .any(|(key, value)| key == name && doors.browsers.iter().any(|b| b == value))
    }

    /// Lets the browser that used the link in, and makes a new link for the next one.
    fn let_in(&self, secret_used: &str) -> Result<Option<Reply>> {
        let (next, browser) = (secret(32)?, secret(32)?);
        {
            let mut doors = self.doors();
            if doors.secret != secret_used {
                return Ok(None);
            }
            doors.secret = next;
            doors.browsers.push(browser.clone());
        }
        self.publish()?;
        Ok(Some(
            Reply::empty(303).with("Location", "/".to_owned()).with(
                "Set-Cookie",
                format!(
                    "{}={browser}; HttpOnly; SameSite=Lax; Path=/",
                    self.cookie()
                ),
            ),
        ))
    }

    fn answer(&self, stream: TcpStream) -> Result<()> {
        stream.set_write_timeout(Some(HEAD_TIME))?;
        let mut stream = Timed {
            stream,
            until: Instant::now() + HEAD_TIME,
        };
        let Some(mut request) = Request::read(&mut stream)? else {
            return Ok(());
        };
        stream.until = Instant::now() + BODY_TIME;
        let reply = self.route(&mut request, &mut stream)?;
        reply.write(&mut stream.stream)
    }

    fn route(&self, request: &mut Request, stream: &mut Timed) -> Result<Reply> {
        let whole = request.path.clone();
        let (path, query) = whole.split_once('?').unwrap_or((&whole, ""));
        let method = request.method.clone();
        if let Some(used) = path.strip_prefix("/__fearlezz/open/") {
            // The person follows the link again in the browser it let in.
            if self.knows(request) {
                return Ok(Reply::empty(303).with("Location", "/".to_owned()));
            }
            return self.door(&method, used);
        }
        if !self.knows(request) {
            return Ok(Reply::closed());
        }
        let questions = self.questions()?;
        let Some(q) = questions.newest() else {
            return Ok(Reply::page(410, "This question is over", ""));
        };
        match (method.as_str(), path) {
            ("GET", "/") => Ok(Reply::new(200, "text/html; charset=utf-8", PAGE)),
            ("GET", "/__fearlezz/point.js") => {
                Ok(Reply::new(200, "text/javascript; charset=utf-8", POINT))
            }
            ("GET", "/__fearlezz/question") => Ok(Reply::json(
                200,
                &json!({"id": q.id, "text": q.text, "notes": q.notes.len(), "yes": q.yes.is_some()}),
            )),
            ("GET", "/__fearlezz/picture") => {
                // The page names the question whose picture it wants, so a new one never shows
                // under it.
                let q = questions.find(query).unwrap_or(q);
                let bytes = std::fs::read(&q.picture)
                    .with_context(|| format!("reading {}", q.picture.display()))?;
                let kind =
                    Picture::of(&bytes).map_or("application/octet-stream", Picture::media_type);
                Ok(Reply::new(200, kind, bytes))
            }
            ("POST" | "PUT", _) if !request.is_from_own_page() => Ok(Reply::closed()),
            ("POST", "/__fearlezz/yes") => self.yes(q, &request.body(stream, WORDS)?),
            ("POST", "/__fearlezz/notes") => self.note(&questions, &request.body(stream, WORDS)?),
            ("PUT", path) => {
                let note = path
                    .strip_prefix("/__fearlezz/notes/")
                    .and_then(|rest| rest.strip_suffix("/picture"))
                    .and_then(|id| questions.note(id));
                let Some(note) = note else {
                    return Ok(Reply::empty(404));
                };
                let bytes = request.body(stream, PICTURE)?;
                if Picture::of(&bytes) != Some(Picture::Png) {
                    return Ok(Reply::empty(400));
                }
                crate::files::write_atomic(&note_picture(&self.folder, &note.id), &bytes)?;
                Ok(Reply::empty(204))
            }
            _ => Ok(Reply::empty(404)),
        }
    }

    /// The link itself: looking at it shows a button, so a chat's preview of the link never
    /// uses it up, and pressing the button lets this browser in.
    fn door(&self, method: &str, used: &str) -> Result<Reply> {
        if self.doors().secret != used {
            return Ok(Reply::closed());
        }
        match (method, self.questions()?.newest()) {
            ("POST", Some(_)) => Ok(self.let_in(used)?.unwrap_or_else(Reply::closed)),
            ("GET" | "HEAD", Some(q)) => Ok(Reply::page(
                200,
                &q.text,
                "<p>Look, and point at what is wrong.</p>\
                 <form method=\"post\"><button>Open</button></form>",
            )),
            _ => Ok(Reply::page(410, "This question is over", "")),
        }
    }

    fn yes(&self, q: &Question, body: &[u8]) -> Result<Reply> {
        match serde_json::from_slice::<Said>(body) {
            Ok(said) if said.question == q.id => {
                let browsers = self.doors().browsers.len();
                self.append(Event::Yes {
                    question: said.question,
                    browsers,
                })?;
                Ok(Reply::empty(204))
            }
            Ok(_) => Ok(Reply::empty(409)),
            Err(_) => Ok(Reply::empty(400)),
        }
    }

    /// Takes a note on any question of the journal: the person may have been writing it when
    /// the agent asked again, and words are never lost.
    fn note(&self, questions: &Questions, body: &[u8]) -> Result<Reply> {
        let Ok(noted) = serde_json::from_slice::<Noted>(body) else {
            return Ok(Reply::empty(400));
        };
        if questions.find(&noted.question).is_none() {
            return Ok(Reply::empty(404));
        }
        let words = noted.words.trim();
        if words.is_empty() || !noted.region.fits() {
            return Ok(Reply::empty(400));
        }
        let id = secret(4)?;
        self.append(Event::Pointed {
            question: noted.question,
            note: Pointed {
                id: id.clone(),
                words: words.to_owned(),
                region: noted.region,
            },
        })?;
        Ok(Reply::json(201, &json!({ "id": id })))
    }

    fn append(&self, event: Event) -> Result<()> {
        Journal::open(&self.common, &self.name)?.append(Timestamp::now(), event)
    }
}

/// A connection whose reads all end by one moment, so a slow one cannot hold its thread.
struct Timed {
    stream: TcpStream,
    until: Instant,
}

impl std::io::Read for Timed {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        self.stream.read(into)
    }
}

/// The head of one request, and the first bytes of its body that came with it.
struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    rest: Vec<u8>,
}

impl Request {
    /// Reads a request's head; none when the browser hung up without one.
    fn read(stream: &mut Timed) -> Result<Option<Request>> {
        let mut read = Vec::new();
        let mut chunk = [0; 8 * 1024];
        loop {
            let n = stream.read(&mut chunk).context("reading a request")?;
            if n == 0 {
                return Ok(None);
            }
            read.extend_from_slice(chunk.get(..n).unwrap_or_default());
            let mut headers = [httparse::EMPTY_HEADER; 128];
            let mut head = httparse::Request::new(&mut headers);
            if let httparse::Status::Complete(end) =
                head.parse(&read).context("a request that is no HTTP")?
            {
                return Ok(Some(Request {
                    method: head.method.unwrap_or_default().to_owned(),
                    path: head.path.unwrap_or_default().to_owned(),
                    headers: head
                        .headers
                        .iter()
                        .map(|h| {
                            (
                                h.name.to_ascii_lowercase(),
                                String::from_utf8_lossy(h.value).into_owned(),
                            )
                        })
                        .collect(),
                    rest: read.get(end..).unwrap_or_default().to_vec(),
                }));
            }
            if read.len() > HEAD {
                bail!("a request whose head is over {HEAD} bytes");
            }
        }
    }

    /// The values of the header `name`, given in lower case.
    fn headers(&self, name: &str) -> impl Iterator<Item = &str> {
        self.headers
            .iter()
            .filter(move |(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Whether a page of the gate itself sent this: every port of localhost is one site to a
    /// browser, so its cookie rules alone would let another local page answer.
    fn is_from_own_page(&self) -> bool {
        let host = self.headers("host").next();
        let origin = self
            .headers("origin")
            .next()
            .and_then(|o| o.split_once("://"))
            .map(|(_, host)| host);
        host.is_some() && host == origin
    }

    /// The whole body, of at most `most` bytes.
    fn body(&mut self, stream: &mut Timed, most: usize) -> Result<Vec<u8>> {
        let length: usize = self
            .headers("content-length")
            .next()
            .and_then(|l| l.parse().ok())
            .context("a request whose body has no length")?;
        if length > most {
            bail!("a request whose body is over {most} bytes");
        }
        let mut body = std::mem::take(&mut self.rest);
        body.truncate(length);
        let missing = u64::try_from(length - body.len())?;
        stream
            .take(missing)
            .read_to_end(&mut body)
            .context("reading a request's body")?;
        if body.len() < length {
            bail!("a request that ended before its body did");
        }
        Ok(body)
    }
}

/// One answer of the gate's own.
struct Reply {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn new(status: u16, kind: &str, body: impl Into<Vec<u8>>) -> Reply {
        Reply {
            status,
            headers: vec![("Content-Type", kind.to_owned())],
            body: body.into(),
        }
    }

    fn empty(status: u16) -> Reply {
        Reply {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    fn json(status: u16, value: &serde_json::Value) -> Reply {
        Reply::new(status, "application/json", value.to_string())
    }

    /// A page of one heading, `title`, which is escaped, and `more`, which is HTML.
    fn page(status: u16, title: &str, more: &str) -> Reply {
        let title = title
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        Reply::new(
            status,
            "text/html; charset=utf-8",
            format!(
                "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\">\
                 <meta name=\"viewport\" content=\"width=device-width\"><title>Fearlezz</title>\
                 <style>:root{{color-scheme:light dark}}body{{font:18px/1.5 system-ui;\
                 max-width:30em;margin:15vh auto;padding:1em}}button{{font:inherit;\
                 padding:.6em 1.2em}}</style><h1>{title}</h1>{more}</html>"
            ),
        )
    }

    /// What anyone without the link gets: that it is a gate, and nothing of what it serves.
    fn closed() -> Reply {
        Reply::page(
            403,
            "This needs a link",
            "<p>Each link opens in one browser. Ask the agent for a new one.</p>",
        )
    }

    fn with(mut self, name: &'static str, value: String) -> Reply {
        self.headers.push((name, value));
        self
    }

    fn write(self, stream: &mut TcpStream) -> Result<()> {
        let reason = match self.status {
            200 => "OK",
            201 => "Created",
            204 => "No Content",
            303 => "See Other",
            400 => "Bad Request",
            403 => "Forbidden",
            404 => "Not Found",
            409 => "Conflict",
            410 => "Gone",
            _ => "",
        };
        let mut head = format!("HTTP/1.1 {} {reason}\r\n", self.status);
        for (name, value) in &self.headers {
            head.push_str(name);
            head.push_str(": ");
            head.push_str(value);
            head.push_str("\r\n");
        }
        if self.status != 204 {
            head.push_str("Content-Length: ");
            head.push_str(&self.body.len().to_string());
            head.push_str("\r\n");
        }
        head.push_str(
            "Connection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
             X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n\
             Cross-Origin-Opener-Policy: same-origin\r\nContent-Security-Policy: default-src 'none'; \
             img-src 'self'; script-src 'self'; connect-src 'self'; style-src 'unsafe-inline'; \
             form-action 'self'; base-uri 'none'; frame-ancestors 'none'\r\n\r\n",
        );
        stream.write_all(head.as_bytes())?;
        stream.write_all(&self.body)?;
        Ok(())
    }
}
