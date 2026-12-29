//! Browser push: the host tells a person what waits for them in the browsers they turned push on
//! in, a phone among them once the page is on its home screen. Each browser's subscription is
//! kept in D1 by the person's GitHub user id (`browsers`), with which kinds of ask do not push
//! (`quiet`); this module holds the routes the settings page calls, what a subscription must be
//! to be kept, and sending one push: its payload encrypted for the browser and signed with the
//! host's VAPID key (`crypto.rs`), as plain fetches to the browser's push service. What is sent
//! to whom is `notify.rs`.

use fearlezz_proof::review::AskKind;
use futures_util::future::join_all;
use serde::{Deserialize, Serialize};
use wasm_bindgen::JsValue;
use worker::{
    D1Database, D1PreparedStatement, D1Result, Env, Fetch, Headers, Method, Request, RequestInit,
    Response,
};

use crate::crypto::{self, Vapid};
use crate::{Answer, Config, Refusal, access, now, session};

/// The most browsers one person may push to.
pub(crate) const MOST_BROWSERS: usize = 20;

/// How long the host knows which save of what pushes was a page's last, in milliseconds: far longer
/// than an earlier one is still on its way.
const TURN_MS: f64 = 24.0 * 3600.0 * 1000.0;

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

/// A browser the person turned push on in: where its push service takes pushes
/// for it, its keys, and its name and platform as its `User-Agent` said.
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
    pub off: Vec<AskKind>,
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

/// Whether `text` is written as a browser's id is, which a page names itself like too.
fn is_id(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit())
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
        /// Sound again though one with its tag still shows: something new needs the person.
        alert: bool,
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

/// How long it keeps a close: as long as the ask, so a browser that was away long enough to still
/// be shown one also hears that it was handled.
pub(crate) const CLOSE_TTL: u32 = ASK_TTL;

/// What a push service did with one push.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Sent {
    /// It took it.
    Taken,
    /// The subscription is gone (`404` or `410`): the browser turned push off, or the service
    /// dropped it. The host forgets the browser.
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

/// `GET /api/v2/push/key`: the host's public VAPID key, `{"key"}` base64url, which a
/// browser subscribes with; anyone may read it. `404` when the host pushes nothing.
pub(crate) async fn key(config: &Config) -> Answer {
    let Some(pusher) = Pusher::of(config).await? else {
        return Err(Refusal::new(404, "this host does not push"));
    };
    Ok(Response::from_json(
        &serde_json::json!({ "key": pusher.key() }),
    )?)
}

/// `GET /api/v2/push`: the person's browsers and which kinds do not push (`Push`).
pub(crate) async fn list(req: &Request, env: &Env, config: &Config) -> Answer {
    let person = session::read(req, env)
        .await?
        .ok_or_else(|| Refusal::new(401, "sign in first"))?;
    let user = person.id(env, config).await?;
    let db = env.d1("DB")?;
    let browsers = browsers_of(&db, &[user]).await?;
    let mut answer = Response::from_json(&Push {
        browsers: browsers.into_iter().map(Kept::shown).collect(),
        preferences: Preferences {
            off: quiet(&db, user).await?,
        },
    })?;
    // After Back a browser shows even an old answer it kept: without the last choice, or of who was
    // signed in before, and the next save would keep that.
    answer.headers_mut().set("Cache-Control", "no-store")?;
    Ok(answer)
}

/// `POST /api/v2/push/browsers`: turns push on in this browser, the body its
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
    let user = person.id(env, config).await?;
    let kept = keep(&env.d1("DB")?, user, subscription)
        .await?
        .ok_or_else(|| {
            Refusal::new(
                409,
                format!("push is on in {MOST_BROWSERS} browsers already; turn one off first"),
            )
        })?;
    Ok(Response::from_json(&kept.shown())?)
}

/// `POST /api/v2/push/browsers/<id>/off`: turns push off in the person's browser `id`; `404` for
/// one they do not have.
pub(crate) async fn off(req: Request, env: &Env, config: &Config, id: &str) -> Answer {
    if !is_id(id) {
        return Err(crate::not_found());
    }
    let person = access::speaker(&req, env, config, "turn push off").await?;
    let user = person.id(env, config).await?;
    let gone: Option<String> = env
        .d1("DB")?
        .prepare("DELETE FROM browsers WHERE id = ?1 AND user_id = ?2 RETURNING id")
        .bind(&[id.into(), (user as f64).into()])?
        .first(Some("id"))
        .await?;
    if gone.is_none() {
        return Err(Refusal::new(404, "no such browser"));
    }
    Ok(Response::from_json(&serde_json::json!({ "off": id }))?)
}

/// Which save of a page's one of what pushes is: `n` counts up over the saves `page` sends, a
/// name each page makes up for itself. `after` names the pages before it in the same tab, which are
/// gone: a save of theirs that comes after this one is older, whatever its number.
#[derive(Deserialize)]
struct Turn {
    page: String,
    n: u32,
    #[serde(default)]
    after: Vec<String>,
}

/// The most pages one save may come after.
const MOST_AFTER: usize = 16;

/// `POST /api/v2/push/preferences`: which kinds of ask do not push, `{"off": [kind], "turn":
/// {"page", "n", "after": [page]}}`; answers them as kept, each once and in the order pages show
/// them. A page puts the whole list in each save, so one that ends after a later one of the same
/// page, or of a page that came after it in its tab, changes nothing. Saves of any other page, and
/// those that say no turn, count as they come.
pub(crate) async fn prefer(mut req: Request, env: &Env, config: &Config) -> Answer {
    #[derive(Deserialize)]
    struct Given {
        #[serde(default)]
        off: Vec<AskKind>,
        turn: Option<Turn>,
    }
    let person = access::speaker(&req, env, config, "choose what pushes").await?;
    let Ok(Given { mut off, turn }) = req.json::<Given>().await else {
        return Err(Refusal::new(
            400,
            "send {\"off\": [kind]}, each kind one of merge, look, accept, stuck, conflict, and as \
             \"turn\" the page's name with the number of this save",
        ));
    };
    if let Some(turn) = &turn
        && !is_id(&turn.page)
    {
        return Err(Refusal::new(400, "a page's name is 32 hex digits"));
    }
    if let Some(Turn { page, after, .. }) = &turn
        && (after.len() > MOST_AFTER || after.iter().any(|gone| !is_id(gone) || gone == page))
    {
        return Err(Refusal::new(
            400,
            format!(
                "a save comes after at most {MOST_AFTER} other pages, each named by 32 hex digits"
            ),
        ));
    }
    off.sort();
    off.dedup();
    let user = person.id(env, config).await?;
    let db = env.d1("DB")?;
    Ok(Response::from_json(&Preferences {
        off: choose(&db, user, &off, turn).await?,
    })?)
}

/// Keeps `off` as the kinds that do not push to `user`, unless a later save of the page of `turn`
/// was taken already, and lets no save of the pages it comes after count from here on; the kinds
/// kept then. D1 runs a batch as one transaction, so no other save comes in between, and one that
/// was kept never fails on reading what is kept.
async fn choose(
    db: &D1Database,
    user: u64,
    off: &[AskKind],
    turn: Option<Turn>,
) -> worker::Result<Vec<AskKind>> {
    let kept = quiet_of(db, user)?;
    let user = user as f64;
    let (page, n, after) = turn.map_or((JsValue::NULL, JsValue::NULL, Vec::new()), |t| {
        (t.page.into(), t.n.into(), t.after)
    });
    let now = js_sys::Date::now();
    // Without a turn `page` is NULL, which no row has, so the save counts.
    let counts =
        "NOT EXISTS (SELECT 1 FROM choice_turns WHERE user_id = ?1 AND page = ?2 AND n >= ?3)";
    let results = db.batch(vec![
        // A page that is gone has its last turn, which no save of it is newer than.
        db.prepare(
            "INSERT INTO choice_turns (user_id, page, n, at) SELECT ?1, value, ?3, ?4 FROM json_each(?2) WHERE true \
             ON CONFLICT (user_id, page) DO UPDATE SET n = excluded.n, at = excluded.at",
        )
        .bind(&[
            user.into(),
            serde_json::to_string(&after)?.into(),
            u32::MAX.into(),
            now.into(),
        ])?,
        db.prepare(format!("DELETE FROM quiet WHERE user_id = ?1 AND {counts}"))
            .bind(&[user.into(), page.clone(), n.clone()])?,
        db.prepare(format!(
            "INSERT INTO quiet (user_id, kind) SELECT ?1, value FROM json_each(?4) WHERE {counts}"
        ))
        .bind(&[
            user.into(),
            page.clone(),
            n.clone(),
            serde_json::to_string(off)?.into(),
        ])?,
        db.prepare(
            "INSERT INTO choice_turns (user_id, page, n, at) SELECT ?1, ?2, ?3, ?4 WHERE ?2 IS NOT NULL \
             ON CONFLICT (user_id, page) DO UPDATE SET n = excluded.n, at = excluded.at WHERE excluded.n > n",
        )
        .bind(&[user.into(), page, n, now.into()])?,
        db.prepare("DELETE FROM choice_turns WHERE user_id = ?1 AND at < ?2")
            .bind(&[user.into(), (now - TURN_MS).into()])?,
        kept,
    ])
    .await?;
    let kept = results
        .last()
        .ok_or_else(|| worker::Error::RustError("the batch answered nothing".to_owned()))?;
    kinds(kept)
}

/// `POST /api/v2/push/test`: pushes a test to every browser of the person, forgetting those
/// whose push service says they are gone. Answers how many took it, were gone, and failed; `409`
/// when the host pushes nothing.
pub(crate) async fn test(req: Request, env: &Env, config: &Config) -> Answer {
    let person = access::speaker(&req, env, config, "send a test").await?;
    let Some(pusher) = Pusher::of(config).await? else {
        return Err(Refusal::new(
            409,
            "notifications are not set up on this host: its VAPID key is not set",
        ));
    };
    let user = person.id(env, config).await?;
    let db = env.d1("DB")?;
    let message = Message::Show {
        title: "Push works".to_owned(),
        body: "This is how Fearlezz tells you something needs you.".to_owned(),
        tag: "test".to_owned(),
        url: "/settings".to_owned(),
        later: false,
        alert: true,
    };
    let browsers = browsers_of(&db, &[user]).await?;
    let at = now();
    let answers = join_all(
        browsers
            .iter()
            .map(|b| pusher.send(&b.subscription, &message, Urgency::Normal, 60, at)),
    )
    .await;
    let (mut sent, mut gone, mut failed) = (0, 0, 0);
    for (browser, answer) in browsers.iter().zip(answers) {
        match answer {
            Sent::Taken => sent += 1,
            Sent::Gone => {
                forget(&db, &browser.id).await?;
                gone += 1;
            }
            Sent::Failed(why) => {
                worker::console_log!("a test push to {} failed: {why}", browser.id);
                failed += 1;
            }
        }
    }
    Ok(Response::from_json(
        &serde_json::json!({"sent": sent, "gone": gone, "failed": failed}),
    )?)
}

/// A browser as the host keeps it: whose it is and how it is pushed to.
#[derive(Deserialize)]
pub(crate) struct Kept {
    pub id: String,
    #[serde(rename = "user_id", deserialize_with = "whole")]
    pub user: u64,
    #[serde(deserialize_with = "whole")]
    added: u64,
    #[serde(flatten)]
    pub subscription: Subscription,
}

/// A whole number as D1 hands it over, a float.
fn whole<'de, D: serde::Deserializer<'de>>(from: D) -> Result<u64, D::Error> {
    f64::deserialize(from).map(|n| n as u64)
}

impl Kept {
    /// As the settings page lists it, without its endpoint or keys.
    fn shown(self) -> Browser {
        Browser {
            id: self.id,
            name: self.subscription.name,
            platform: self.subscription.platform,
            added: self.added as i64,
        }
    }
}

const KEPT: &str = "id, user_id, endpoint, p256dh, auth, name, platform, added";

/// The browsers of the people with GitHub user ids `users`, oldest first.
pub(crate) async fn browsers_of(db: &D1Database, users: &[u64]) -> worker::Result<Vec<Kept>> {
    db.prepare(format!(
        "SELECT {KEPT} FROM browsers WHERE user_id IN (SELECT value FROM json_each(?1)) ORDER BY added, id"
    ))
    .bind(&[serde_json::to_string(users)?.into()])?
    .all()
    .await?
    .results()
}

/// Keeps `subscription` as a browser of `user`, in place of what the host held of that browser:
/// turned on again it keeps when it first was, and turned on by someone else it is theirs from
/// now on, so it never shows the notifications of who used it before. None when `user` has
/// `MOST_BROWSERS` others.
async fn keep(
    db: &D1Database,
    user: u64,
    subscription: Subscription,
) -> worker::Result<Option<Kept>> {
    let id = id_of(&subscription.endpoint).await?;
    db.prepare(format!(
        "INSERT INTO browsers ({KEPT}) SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8 \
         WHERE (SELECT COUNT(*) FROM browsers WHERE user_id = ?2 AND id != ?1) < ?9 \
         ON CONFLICT (id) DO UPDATE SET \
           added = CASE WHEN user_id = excluded.user_id THEN added ELSE excluded.added END, \
           user_id = excluded.user_id, endpoint = excluded.endpoint, p256dh = excluded.p256dh, \
           auth = excluded.auth, name = excluded.name, platform = excluded.platform \
         RETURNING {KEPT}"
    ))
    .bind(&[
        id.into(),
        (user as f64).into(),
        subscription.endpoint.into(),
        subscription.p256dh.into(),
        subscription.auth.into(),
        subscription.name.into(),
        subscription.platform.into(),
        js_sys::Date::now().into(),
        (MOST_BROWSERS as f64).into(),
    ])?
    .first(None)
    .await
}

/// Forgets browser `id`, which its push service no longer knows.
pub(crate) async fn forget(db: &D1Database, id: &str) -> worker::Result<()> {
    db.prepare("DELETE FROM browsers WHERE id = ?1")
        .bind(&[id.into()])?
        .run()
        .await?;
    Ok(())
}

/// The kinds of ask `user` turned off, in the order pages show them.
async fn quiet(db: &D1Database, user: u64) -> worker::Result<Vec<AskKind>> {
    kinds(&quiet_of(db, user)?.all().await?)
}

/// Reads the kinds of ask `user` turned off, for `kinds`.
fn quiet_of(db: &D1Database, user: u64) -> worker::Result<D1PreparedStatement> {
    db.prepare("SELECT kind FROM quiet WHERE user_id = ?1")
        .bind(&[(user as f64).into()])
}

/// The kinds `quiet_of` read, in the order pages show them.
fn kinds(read: &D1Result) -> worker::Result<Vec<AskKind>> {
    #[derive(Deserialize)]
    struct Quiet {
        kind: AskKind,
    }
    let mut off: Vec<AskKind> = read
        .results::<Quiet>()?
        .into_iter()
        .map(|q| q.kind)
        .collect();
    off.sort();
    Ok(off)
}

/// The longest a push's title may be, in characters; its body may be twice as long. Both stay far
/// inside the 4079 bytes one record holds.
pub(crate) const LONGEST_TITLE: usize = 120;

/// `text` on one line, cut to `most` characters with an ellipsis when it was longer.
pub(crate) fn cut(text: &str, most: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= most {
        return text;
    }
    let mut cut: String = text.chars().take(most - 1).collect();
    cut.push('…');
    cut
}

/// Whether `subscription`'s push service is Apple's. Safari ends a subscription that is pushed
/// to without a notification shown, so a close is never sent there: the notification stays
/// until the person opens it, and the page then shows what waits now.
pub(crate) fn shows_every_push(subscription: &Subscription) -> bool {
    url::Url::parse(&subscription.endpoint)
        .ok()
        .and_then(|e| {
            e.host_str()
                .map(|h| h == "web.push.apple.com" || h.ends_with(".push.apple.com"))
        })
        .unwrap_or(false)
}
