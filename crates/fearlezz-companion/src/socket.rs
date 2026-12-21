//! The one socket `sync` holds to the person's space on the proof host
//! (`GET /api/track/v1/companion`, opened with the proving CLI's sign in), down which the space
//! tells what the person said there (`fearlezz_track::Down`). Nothing goes up it but pings.

use std::io;
use std::net::{TcpStream, ToSocketAddrs as _};
use std::time::{Duration, Instant};

use fearlezz_track::Down;
use tungstenite::client::IntoClientRequest as _;
use tungstenite::http::HeaderValue;
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

use crate::VERSION;

/// How long opening the socket may take.
const OPENING: Duration = Duration::from_secs(10);

/// How often a ping keeps the connection from looking idle to what lies between.
const PING: Duration = Duration::from_secs(30);

/// An open socket.
pub(crate) struct Socket {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    pinged: Instant,
}

/// What opening the socket came to.
pub(crate) enum Opened {
    Open(Box<Socket>),
    /// The sign in does not hold.
    Refused,
    /// The host has no such route: one from before the socket.
    Missing,
    /// It could not be reached or answered something else; try again later.
    Failed,
}

/// The socket's address on `host` (`https://` becomes `wss://`), and the host and port to reach.
fn address(host: &str) -> Option<(String, String, u16)> {
    let (scheme, rest, port) = if let Some(rest) = host.strip_prefix("https://") {
        ("wss", rest, 443)
    } else {
        ("ws", host.strip_prefix("http://")?, 80)
    };
    let authority = rest.split('/').next()?;
    let (name, port) = if let Some(v6) = authority.strip_prefix('[') {
        let (name, after) = v6.split_once(']')?;
        let port = after
            .strip_prefix(':')
            .map_or(Some(port), |p| p.parse().ok())?;
        (name, port)
    } else {
        match authority.rsplit_once(':') {
            Some((name, p)) => (name, p.parse().ok()?),
            None => (authority, port),
        }
    };
    let name = name.to_owned();
    Some((
        format!("{scheme}://{rest}/api/track/v1/companion"),
        name,
        port,
    ))
}

/// Opens the socket to `host` with `token`.
pub(crate) fn open(host: &str, token: &str) -> Opened {
    try_open(host, token).unwrap_or(Opened::Failed)
}

fn try_open(host: &str, token: &str) -> Result<Opened, String> {
    let (url, name, port) = address(host).ok_or_else(|| format!("{host} is no http(s) address"))?;
    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|e| e.to_string())?;
    let headers = request.headers_mut();
    let bearer = HeaderValue::from_str(&format!("Bearer {token}"))
        // Its error would only repeat the token.
        .map_err(|_token| "the sign in's token is no header value: run fearlezz setup login")?;
    headers.insert("Authorization", bearer);
    headers.insert(
        "User-Agent",
        HeaderValue::from_str(&format!("fearlezz-companion/{VERSION}"))
            .map_err(|e| e.to_string())?,
    );
    let addr = (name.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or_else(|| format!("{name} has no address"))?;
    let stream = TcpStream::connect_timeout(&addr, OPENING).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(OPENING))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(OPENING))
        .map_err(|e| e.to_string())?;
    match tungstenite::client_tls(request, stream) {
        Ok((ws, _)) => Ok(Opened::Open(Box::new(Socket {
            ws,
            pinged: Instant::now(),
        }))),
        Err(tungstenite::HandshakeError::Failure(tungstenite::Error::Http(answer))) => {
            Ok(match answer.status().as_u16() {
                401 => Opened::Refused,
                404 | 405 | 426 => Opened::Missing,
                _ => Opened::Failed,
            })
        }
        Err(e) => Err(e.to_string()),
    }
}

impl Socket {
    /// What the space says within `wait`, in order; an error when the socket closed.
    pub(crate) fn read(&mut self, wait: Duration) -> Result<Vec<Down>, String> {
        if self.pinged.elapsed() >= PING {
            self.ws
                .send(Message::Ping(Vec::new().into()))
                .map_err(|e| e.to_string())?;
            self.pinged = Instant::now();
        }
        self.set_timeout(wait.max(Duration::from_millis(1)))
            .map_err(|e| e.to_string())?;
        let mut said = Vec::new();
        loop {
            match self.ws.read() {
                Ok(Message::Text(text)) => {
                    if let Ok(down) = serde_json::from_str::<Down>(&text) {
                        said.push(down);
                    }
                    // Whatever else is there is read at once.
                    self.set_timeout(Duration::from_millis(1))
                        .map_err(|e| e.to_string())?;
                }
                Ok(Message::Close(_)) => return Err("the host closed the socket".into()),
                Ok(
                    Message::Binary(_) | Message::Ping(_) | Message::Pong(_) | Message::Frame(_),
                ) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(said);
                }
                Err(e) => return Err(e.to_string()),
            }
        }
    }

    fn set_timeout(&mut self, wait: Duration) -> io::Result<()> {
        match self.ws.get_mut() {
            MaybeTlsStream::Plain(s) => s.set_read_timeout(Some(wait)),
            MaybeTlsStream::Rustls(s) => s.get_mut().set_read_timeout(Some(wait)),
            _ => Ok(()),
        }
    }
}
