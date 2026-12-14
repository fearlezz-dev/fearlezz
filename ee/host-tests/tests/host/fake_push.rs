//! A fake push service on a local port: it keeps every push the host sends, with its path,
//! headers and body, and answers each path as a test says (`201` unless told otherwise). A
//! `Subscriber` is a browser's side: its keys, the subscription it hands the host, and the
//! decryption of what the host pushed to it (RFC 8291).

use std::collections::BTreeMap;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex, OnceLock};

use aes_gcm::aead::{Aead as _, KeyInit as _};
use aes_gcm::{Aes128Gcm, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hkdf::Hkdf;
use p256::elliptic_curve::sec1::ToEncodedPoint as _;
use rand::RngCore as _;
use serde_json::{Value, json};
use sha2::Sha256;

/// One push as the fake service received it.
#[derive(Clone, Debug)]
pub(crate) struct Received {
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Received {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Default)]
struct State {
    received: Vec<Received>,
    answers: BTreeMap<String, u16>,
}

pub(crate) struct FakePush {
    pub url: String,
    state: Arc<Mutex<State>>,
}

static PUSH: OnceLock<FakePush> = OnceLock::new();

/// The one fake push service the tests share; each test pushes to paths of its own.
pub(crate) fn fake_push() -> &'static FakePush {
    PUSH.get_or_init(|| {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let shared = Arc::clone(&state);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = Arc::clone(&shared);
                std::thread::spawn(move || {
                    if let Err(error) = serve(stream, &shared) {
                        eprintln!("the fake push service dropped a push: {error}");
                    }
                });
            }
        });
        FakePush { url, state }
    })
}

fn serve(stream: std::net::TcpStream, state: &Mutex<State>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
    let mut headers = Vec::new();
    loop {
        let mut header = String::new();
        reader.read_line(&mut header)?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            headers.push((name.trim().to_owned(), value.trim().to_owned()));
        }
    }
    let length = headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let status = {
        let mut state = state
            .lock()
            .map_err(|_| std::io::Error::other("the fake push service's state is poisoned"))?;
        let status = state.answers.get(&path).copied().unwrap_or(201);
        state.received.push(Received {
            path,
            headers,
            body,
        });
        status
    };
    let mut stream = stream;
    write!(
        stream,
        "HTTP/1.1 {status} Pushed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
}

impl FakePush {
    /// Answers every push to `path` with `status` from now on.
    pub(crate) fn answer(&self, path: &str, status: u16) {
        self.state
            .lock()
            .unwrap()
            .answers
            .insert(path.to_owned(), status);
    }

    /// The pushes received at `path` so far, oldest first.
    pub(crate) fn at(&self, path: &str) -> Vec<Received> {
        self.state
            .lock()
            .unwrap()
            .received
            .iter()
            .filter(|r| r.path == path)
            .cloned()
            .collect()
    }
}

/// A browser's side of a subscription: its keys and where its push service takes pushes.
pub(crate) struct Subscriber {
    key: p256::SecretKey,
    auth: [u8; 16],
    pub path: String,
}

impl Subscriber {
    /// A browser subscribed at `path` of the fake push service.
    pub(crate) fn at(path: &str) -> Subscriber {
        let mut auth = [0; 16];
        rand::thread_rng().fill_bytes(&mut auth);
        Subscriber {
            key: p256::SecretKey::random(&mut rand::thread_rng()),
            auth,
            path: path.to_owned(),
        }
    }

    pub(crate) fn endpoint(&self) -> String {
        format!("{}{}", fake_push().url, self.path)
    }

    /// The subscription as `PushSubscription.toJSON()` gives it.
    pub(crate) fn json(&self) -> Value {
        json!({
            "endpoint": self.endpoint(),
            "expirationTime": null,
            "keys": {
                "p256dh": URL_SAFE_NO_PAD.encode(self.key.public_key().to_encoded_point(false).as_bytes()),
                "auth": URL_SAFE_NO_PAD.encode(self.auth),
            },
        })
    }

    /// The JSON the host pushed, decrypted as the browser decrypts it (RFC 8291).
    pub(crate) fn open(&self, body: &[u8]) -> Value {
        let (salt, rest) = body.split_at(16);
        let record_size = u32::from_be_bytes(rest[..4].try_into().unwrap());
        assert_eq!(record_size, 4096, "the record size");
        let id_length = usize::from(rest[4]);
        let sender = &rest[5..5 + id_length];
        let sealed = &rest[5 + id_length..];
        let sender = p256::PublicKey::from_sec1_bytes(sender).expect("the sender's key");
        let shared = p256::ecdh::diffie_hellman(self.key.to_nonzero_scalar(), sender.as_affine());
        let ours = self.key.public_key().to_encoded_point(false);
        let mut info = b"WebPush: info\0".to_vec();
        info.extend_from_slice(ours.as_bytes());
        info.extend_from_slice(sender.to_encoded_point(false).as_bytes());
        let mut ikm = [0; 32];
        Hkdf::<Sha256>::new(Some(&self.auth), shared.raw_secret_bytes())
            .expand(&info, &mut ikm)
            .unwrap();
        let prk = Hkdf::<Sha256>::new(Some(salt), &ikm);
        let (mut cek, mut nonce) = ([0; 16], [0; 12]);
        prk.expand(b"Content-Encoding: aes128gcm\0", &mut cek)
            .unwrap();
        prk.expand(b"Content-Encoding: nonce\0", &mut nonce)
            .unwrap();
        let mut plain = Aes128Gcm::new_from_slice(&cek)
            .unwrap()
            .decrypt(Nonce::from_slice(&nonce), sealed)
            .expect("the push decrypts with the browser's keys");
        while plain.last() == Some(&0) {
            plain.pop();
        }
        assert_eq!(plain.pop(), Some(2), "one last record, delimited by 2");
        serde_json::from_slice(&plain).unwrap()
    }
}
