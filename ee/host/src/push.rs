//! Browser push: the host tells a person what needs them in the browsers they turned push on
//! in, a phone among them once the page is on its home screen. Each browser's subscription is
//! kept in the person's own space (`space.rs`), with which kinds of ask push; this module holds
//! the routes the settings page calls, what a subscription must be to be kept, and sending one
//! push: its payload encrypted for the browser and signed with the host's VAPID key
//! (`crypto.rs`), as plain fetches to the browser's push service.

use serde::{Deserialize, Serialize};
use worker::{Env, Fetch, Headers, Method, Request, RequestInit, Response};

use crate::crypto::{self, Vapid};
use crate::{Answer, Config, Refusal, access, space};

/// The most browsers one person may push to.
pub(crate) const MOST_BROWSERS: usize = 20;

/// The most a subscription the settings page sends may be, in bytes.
const MOST_SUBSCRIPTION_BYTES: usize = 8 * 1024;

/// The longest endpoint a push service may hand out, in bytes.
const LONGEST_ENDPOINT: usize = 2048;

/// The push services of the browsers there are: Chrome and those built on it, Firefox, Safari
/// and Edge. A subscription to any other host is refused, so the host never fetches a URL a
/// person's page made up.
const PUSH_HOSTS: [&str; 2] = ["fcm.googleapis.com", "web.push.apple.com"];
const PUSH_DOMAINS: [&str; 3] = [
    ".push.services.mozilla.com",
    ".notify.windows.com",
    ".push.apple.com",
];

/// A browser the person turned push on in, as the space keeps it: where its push service takes
/// pushes for it, its keys, and its name and platform as its `User-Agent` said.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Subscription {
    pub endpoint: String,
    /// The browser's P-256 public key, base64url, uncompressed.
    pub p256dh: String,
    /// The browser's auth secret, base64url, 16 bytes.
    pub auth: String,
    pub name: String,
    pub platform: String,
}

/// A browser as the settings page lists it, without its endpoint or keys: its `id` (the start
/// of the SHA-256 of its endpoint, which the page computes for its own to know it), its name
/// and platform, and when push was turned on in it (milliseconds since the epoch).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Browser {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub added: i64,
}

/// Which kinds of ask push. A kind is on unless the person turned it off, so a kind added later
/// pushes from the start.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Preferences {
    #[serde(default)]
    pub off: Vec<fearlezz_track::WaitKind>,
}

/// What the settings page reads: the browsers and the preferences.
#[derive(Serialize, Deserialize)]
pub(crate) struct Push {
    pub browsers: Vec<Browser>,
    #[serde(flatten)]
    pub preferences: Preferences,
}

/// The id of the browser with `endpoint`: the first 16 bytes of its SHA-256, as hex.
pub(crate) async fn id_of(endpoint: &str) -> worker::Result<String> {
    let mut hex = crypto::sha256_hex(endpoint.as_bytes()).await?;
    hex.truncate(32);
    Ok(hex)
}

/// What the service worker is told (`ee/app/public/sw.js`): show a notification, or close the
/// one with a tag.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Message {
    Show {
        title: String,
        body: String,
        /// A later notification with the same tag replaces it.
        tag: String,
        /// Where Open leads, a path on the app origin.
        url: String,
        /// Besides Open: Later, which only closes it.
        later: bool,
    },
    /// The notification with `tag` no longer needs the person.
    Close { tag: String },
}

impl Message {
    fn tag(&self) -> &str {
        match self {
            Message::Show { tag, .. } | Message::Close { tag } => tag,
        }
    }
}

/// How soon a push service should deliver (`Urgency`).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Urgency {
    /// A close: it may wait until the device is awake anyway.
    Low,
    Normal,
    /// An ask that needs the person.
    High,
}

impl Urgency {
    fn word(self) -> &'static str {
        match self {
            Urgency::Low => "low",
            Urgency::Normal => "normal",
            Urgency::High => "high",
        }
    }
}

/// How long a push service keeps an ask for a browser that is away, in seconds: a day.
pub(crate) const ASK_TTL: u32 = 24 * 3600;

/// How long it keeps a close: an hour, after which a browser that was away reads the ask's
/// state when it opens the page.
pub(crate) const CLOSE_TTL: u32 = 3600;

/// What a push service did with one push.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Sent {
    /// It took it.
    Taken,
    /// The subscription is gone (`404` or `410`): the browser turned push off, or the service
    /// dropped it. The space forgets the browser.
    Gone,
    /// It refused or could not be reached, for this reason; the browser stays.
    Failed(String),
}

/// Sends pushes: the host's VAPID key and its origin, which names it to push services.
pub(crate) struct Pusher {
    vapid: Vapid,
    subject: String,
}

impl Pusher {
    /// The pusher, when the host has a VAPID key; without one it pushes nothing.
    pub(crate) async fn of(config: &Config) -> worker::Result<Option<Pusher>> {
        let Some(pem) = config.vapid_key.as_deref() else {
            return Ok(None);
        };
        Ok(Some(Pusher {
            vapid: crypto::vapid(pem).await?,
            subject: config.app_origin.clone(),
        }))
    }

    /// The host's public key, base64url, which a browser subscribes with.
    pub(crate) fn key(&self) -> String {
        crypto::base64url(&self.vapid.public)
    }

    /// Sends `message` to `to`, kept by its push service `ttl` seconds at most while the browser
    /// is away. Its tag is the push's `Topic`, so a push not yet delivered is replaced by a later
    /// one of the same tag. A push that cannot be made or sent, or takes over 10 seconds, failed.
    pub(crate) async fn send(
        &self,
        to: &Subscription,
        message: &Message,
        urgency: Urgency,
        ttl: u32,
        now: i64,
    ) -> Sent {
        match self.request(to, message, urgency, ttl, now).await {
            Ok(request) => request,
            Err(error) => Sent::Failed(format!("not made: {error}")),
        }
    }

    async fn request(
        &self,
        to: &Subscription,
        message: &Message,
        urgency: Urgency,
        ttl: u32,
        now: i64,
    ) -> worker::Result<Sent> {
        let endpoint = url::Url::parse(&to.endpoint)
            .map_err(|e| worker::Error::RustError(format!("a kept endpoint is no URL: {e}")))?;
        let body = crypto::push_encrypt(
            &crypto::base64url_decode(&to.p256dh)?,
            &crypto::base64url_decode(&to.auth)?,
            &serde_json::to_vec(message)?,
        )
        .await?;
        let headers = Headers::new();
        headers.set(
            "Authorization",
            &crypto::vapid_authorization(&self.vapid, &endpoint, &self.subject, now).await?,
        )?;
        headers.set("Content-Encoding", "aes128gcm")?;
        headers.set("Content-Type", "application/octet-stream")?;
        headers.set("TTL", &ttl.to_string())?;
        headers.set("Urgency", urgency.word())?;
        headers.set("Topic", &topic(message.tag()))?;
        let mut init = RequestInit::new();
        init.with_method(Method::Post)
            .with_headers(headers)
            .with_body(Some(js_sys::Uint8Array::from(body.as_slice()).into()));
        let request = Request::new_with_init(endpoint.as_str(), &init)?;
        let mut answer = match Fetch::Request(request)
            .send_with_signal(&crate::github::timeout())
            .await
        {
            Ok(answer) => answer,
            Err(error) => return Ok(Sent::Failed(format!("not reached: {error}"))),
        };
        Ok(match answer.status_code() {
            200..=299 => Sent::Taken,
            404 | 410 => Sent::Gone,
            status => Sent::Failed(format!(
                "{status}: {}",
                answer.text().await.unwrap_or_default()
            )),
        })
    }
}

/// A push's `Topic`: at most 32 characters of the URL safe base64 alphabet.
fn topic(tag: &str) -> String {
    tag.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(32)
        .collect()
}

/// Whether `endpoint` is a push service's: HTTPS on a known push host. The tests' fake push
/// service is plain HTTP on this machine, which only a worker built for them takes.
fn known(endpoint: &url::Url) -> bool {
    #[cfg(feature = "test-hooks")]
    if endpoint.scheme() == "http" && endpoint.host_str() == Some("127.0.0.1") {
        return true;
    }
    let Some(host) = endpoint.host_str() else {
        return false;
    };
    endpoint.scheme() == "https"
        && endpoint.port().is_none()
        && (PUSH_HOSTS.contains(&host) || PUSH_DOMAINS.iter().any(|d| host.ends_with(d)))
}

/// A browser's name and platform from its `User-Agent`, as the settings page lists it:
/// `("Firefox", "Linux")`. A page on an iPhone's home screen names no browser.
pub(crate) fn named(agent: &str) -> (String, String) {
    let has = |word: &str| agent.contains(word);
    let platform = if has("iPhone") {
        "iPhone"
    } else if has("iPad") {
        "iPad"
    } else if has("Android") {
        "Android"
    } else if has("CrOS") {
        "ChromeOS"
    } else if has("Macintosh") || has("Mac OS X") {
        "macOS"
    } else if has("Windows") {
        "Windows"
    } else if has("Linux") {
        "Linux"
    } else {
        "another system"
    };
    let name = if has("Edg/") || has("EdgA/") || has("EdgiOS/") {
        "Edge"
    } else if has("OPR/") {
        "Opera"
    } else if has("Firefox/") || has("FxiOS/") {
        "Firefox"
    } else if has("Chrome/") || has("CriOS/") {
        "Chrome"
    } else if has("Safari/") {
        "Safari"
    } else if matches!(platform, "iPhone" | "iPad") {
        "Home screen app"
    } else {
        "A browser"
    };
    (name.to_owned(), platform.to_owned())
}

/// `GET /api/track/v1/push/key`: the host's public VAPID key, `{"key"}` base64url, which a
/// browser subscribes with; anyone may read it. `404` when the host pushes nothing.
pub(crate) async fn key(config: &Config) -> Answer {
    let Some(pusher) = Pusher::of(config).await? else {
        return Err(Refusal::new(404, "this host does not push"));
    };
    Ok(Response::from_json(
        &serde_json::json!({ "key": pusher.key() }),
    )?)
}

/// `GET /api/track/v1/push`: the person's browsers and which kinds push (`Push`).
pub(crate) async fn list(req: &Request, env: &Env, config: &Config) -> Answer {
    let person = space::signed_in(req, env).await?;
    space::forward(env, config, &person, Method::Get, "/push", None).await
}

/// `POST /api/track/v1/push/browsers`: turns push on in this browser, the body its
/// subscription as `PushSubscription.toJSON()` gives it (`{"endpoint", "keys": {"p256dh",
/// "auth"}}`), named from the request's `User-Agent`. Answers the browser (`Browser`); `400`
/// for an endpoint that is no push service's or keys that are no keys, `409` past
/// `MOST_BROWSERS`.
pub(crate) async fn subscribe(mut req: Request, env: &Env, config: &Config) -> Answer {
    #[derive(Deserialize)]
    struct Keys {
        p256dh: String,
        auth: String,
    }
    #[derive(Deserialize)]
    struct Given {
        endpoint: String,
        keys: Keys,
    }
    let person = access::speaker(&req, env, config, "turn push on").await?;
    let agent = req.headers().get("User-Agent")?.unwrap_or_default();
    let body = req.bytes().await?;
    if body.len() > MOST_SUBSCRIPTION_BYTES {
        return Err(Refusal::new(413, "a subscription is at most 8 KiB"));
    }
    let given: Given = serde_json::from_slice(&body).map_err(|e| {
        Refusal::new(
            400,
            format!("send the subscription as PushSubscription.toJSON() gives it: {e}"),
        )
    })?;
    let endpoint = url::Url::parse(&given.endpoint)
        .ok()
        .filter(|e| given.endpoint.len() <= LONGEST_ENDPOINT && known(e))
        .ok_or_else(|| Refusal::new(400, "the endpoint is no browser push service's"))?;
    let p256dh = crypto::base64url_decode(&given.keys.p256dh).unwrap_or_default();
    let auth = crypto::base64url_decode(&given.keys.auth).unwrap_or_default();
    if p256dh.len() != 65
        || p256dh.first() != Some(&4)
        || auth.len() != 16
        || !crypto::is_push_key(&p256dh).await
    {
        return Err(Refusal::new(
            400,
            "the keys are no push keys: p256dh is a P-256 point, auth 16 bytes",
        ));
    }
    let (name, platform) = named(&agent);
    let subscription = Subscription {
        endpoint: endpoint.to_string(),
        p256dh: crypto::base64url(&p256dh),
        auth: crypto::base64url(&auth),
        name,
        platform,
    };
    space::forward(
        env,
        config,
        &person,
        Method::Post,
        "/push/browsers",
        Some(serde_json::to_string(&subscription)?),
    )
    .await
}

/// `POST /api/track/v1/push/browsers/<id>/off`: turns push off in browser `id`; `404` for
/// one the space does not have.
pub(crate) async fn off(req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(crate::not_found());
    }
    space::say(req, env, config, &format!("/push/off?id={id}")).await
}

/// The longest a push's title may be, in characters; its body may be twice as long. Both stay far
/// inside the 4079 bytes one record holds.
const LONGEST_TITLE: usize = 120;

/// `text` on one line, cut to `most` characters with an ellipsis when it was longer.
fn cut(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= most {
        return text;
    }
    let mut cut: String = text.chars().take(most - 1).collect();
    cut.push('…');
    cut
}

/// What an agent is called in a push.
fn agent_name(agent: fearlezz_track::Agent) -> &'static str {
    match agent {
        fearlezz_track::Agent::ClaudeCode => "Claude Code",
        fearlezz_track::Agent::Codex => "Codex",
        fearlezz_track::Agent::Antigravity => "Antigravity",
        fearlezz_track::Agent::Cursor => "Cursor",
        fearlezz_track::Agent::Other => "An agent",
    }
}

/// The tag of wait `id`'s notification: a later push of the same wait replaces it.
pub(crate) fn tag(id: u64) -> String {
    format!("wait-{id}")
}

/// The push of an ask that needs the person: its title says what it asks (`Merge “Settings and
/// admin”?`), its body where and who waits (`owner/repo · Claude Code waits.`, or for a work its
/// pull request and why it asks or why GitHub refused), and Open leads to its focus on the needs
/// page. A browser heads a notification with the host's own name, so the repository is in the
/// body. `repository` is where the session asking works, when it said.
pub(crate) fn asking(wait: &fearlezz_track::Wait, repository: Option<&str>) -> Message {
    use fearlezz_track::WaitKind;
    let words = cut(&wait.ask.words, LONGEST_TITLE);
    let (title, body) = if let Some(work) = wait.work() {
        let quoted = format!("“{}”", cut(&work.title, LONGEST_TITLE - 16));
        let title = match wait.kind {
            WaitKind::Merge => format!("Merge {quoted}?"),
            WaitKind::Accept => format!("Accept {quoted}?"),
            WaitKind::Look => format!("Look at {quoted}"),
            WaitKind::ByHand => format!("{quoted} is stuck"),
            WaitKind::Question | WaitKind::Permission | WaitKind::FullSend => quoted,
        };
        // A merge's own words repeat its title; what it waits on is that its proof passed.
        let said = match (&wait.refused, wait.kind) {
            (Some(refused), _) => refused.as_str(),
            (None, WaitKind::Merge) => "Checks passed.",
            (None, _) => &words,
        };
        let body = format!("{} #{} · {said}", work.repository, work.pull);
        (title, body)
    } else {
        let agent = wait.session().map_or("An agent", |s| agent_name(s.agent));
        let title = match wait.kind {
            WaitKind::Permission if !words.is_empty() => format!("Allow {words}?"),
            WaitKind::Permission => format!("{agent} asks to go on"),
            WaitKind::FullSend => format!("Full send for {agent}?"),
            WaitKind::Question
            | WaitKind::Merge
            | WaitKind::Accept
            | WaitKind::Look
            | WaitKind::ByHand => {
                if words.is_empty() {
                    format!("{agent} asks you")
                } else {
                    words
                }
            }
        };
        let place = repository.map(|r| format!("{r} · ")).unwrap_or_default();
        (title, format!("{place}{agent} waits."))
    };
    Message::Show {
        title: cut(&title, LONGEST_TITLE),
        body: cut(&body, 2 * LONGEST_TITLE),
        tag: tag(wait.id),
        url: format!("/?ask={}", wait.id),
        later: true,
    }
}

/// Whether `subscription`'s push service is Apple's. Safari ends a subscription that is pushed
/// to without a notification shown, so a close is never sent there: the notification stays
/// until the person opens it, and the page then shows the ask answered.
pub(crate) fn shows_every_push(subscription: &Subscription) -> bool {
    url::Url::parse(&subscription.endpoint)
        .ok()
        .and_then(|e| {
            e.host_str()
                .map(|h| h == "web.push.apple.com" || h.ends_with(".push.apple.com"))
        })
        .unwrap_or(false)
}
