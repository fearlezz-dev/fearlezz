//! Browser push: what the host sends a push service. The payload is encrypted as RFC 8291
//! says (aes128gcm), and every send carries a VAPID header (RFC 8292) signed with the host's
//! own P-256 key, the `VAPID_KEY` secret. An ask that needs the person pushes each of their
//! browsers at once, tagged by its wait, and a push closes it once it no longer needs them.

use p256::ecdsa::signature::Verifier as _;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::elliptic_curve::sec1::ToEncodedPoint as _;

use super::fake_push::{Received, Subscriber, fake_push};
use super::space::{MINUTE, asked, kind, now_ms, sent, signal};
use super::waits::say;
use super::*;

/// RFC 8291, section 5 and Appendix A: the one encrypted message the RFC spells out, every
/// input fixed.
pub(crate) fn push_encryption_matches_the_rfc_8291_example() {
    let vector = json!({
        "plaintext": URL_SAFE_NO_PAD.encode("When I grow up, I want to be a watermelon"),
        "sender_private": "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw",
        "sender_public": "BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8",
        "subscriber": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
        "auth": "BTBZMqHH6r4Tts7J_aSIgg", // gitleaks:allow (RFC 8291's published example)
        "salt": "DGv6ra1nlYgDCS1FRnbzlw",
    });
    let answer = request(
        "POST",
        "/__test/push/encrypt",
        &[],
        Some(vector.to_string().into_bytes()),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.text(),
        concat!(
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27ml",
            "mlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPT",
            "pK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN",
        ),
        "the header (salt, record size 4096, the sender's key) and the one record, as the RFC has them"
    );
}

/// A fresh encryption of the same message differs each time: a new sender key and salt.
pub(crate) fn each_push_is_encrypted_with_a_fresh_key_and_salt() {
    let body = json!({
        "plaintext": URL_SAFE_NO_PAD.encode("the same words"),
        "subscriber": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
        "auth": "BTBZMqHH6r4Tts7J_aSIgg", // gitleaks:allow (RFC 8291's published example)
    })
    .to_string()
    .into_bytes();
    let first = request("POST", "/__test/push/encrypt", &[], Some(body.clone()));
    let second = request("POST", "/__test/push/encrypt", &[], Some(body));
    assert_eq!(first.status, 200, "{}", first.text());
    let (first, second) = (
        URL_SAFE_NO_PAD.decode(first.text()).unwrap(),
        URL_SAFE_NO_PAD.decode(second.text()).unwrap(),
    );
    assert_eq!(
        &first[16..21],
        &[0, 0, 16, 0, 65],
        "record size 4096, a 65 byte key id"
    );
    assert_ne!(first[..16], second[..16], "a fresh salt");
    assert_ne!(first[21..86], second[21..86], "a fresh sender key");
    assert_eq!(
        first.len(),
        86 + "the same words".len() + 1 + 16,
        "one record and its tag"
    );
}

/// The VAPID header names the push service's origin, expires within a day, names the host as
/// who to reach, and is signed with the host's key, which it gives as `k`.
pub(crate) fn a_push_is_signed_with_the_host_vapid_key() {
    let endpoint = "https://push.example.net/send/abc?x=1";
    let answer = request(
        "POST",
        "/__test/push/vapid",
        &[],
        Some(json!({ "endpoint": endpoint }).to_string().into_bytes()),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    let header = answer.text();
    let rest = header.strip_prefix("vapid t=").expect(&header);
    let (token, key) = rest.split_once(", k=").expect(&header);
    let public = world().vapid.public_key().to_encoded_point(false);
    assert_eq!(
        URL_SAFE_NO_PAD.decode(key).unwrap(),
        public.as_bytes(),
        "k is the host's public key, uncompressed"
    );

    let parts: Vec<&str> = token.split('.').collect();
    assert_eq!(parts.len(), 3, "{token}");
    let head: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
    assert_eq!(
        head,
        json!({"typ": "JWT", "alg": "ES256"}),
        "a JWT signed ES256"
    );
    let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
    assert_eq!(
        claims["aud"], "https://push.example.net",
        "the push service's origin"
    );
    assert_eq!(
        claims["sub"],
        json!(world().worker.url),
        "the host's own origin"
    );
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let exp = claims["exp"].as_u64().unwrap();
    assert!(
        exp > now && exp <= now + 24 * 3600,
        "expires within a day: {exp}"
    );

    let signature = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
    let signature = Signature::from_slice(&signature).expect("r and s, 64 bytes, as JWS has them");
    VerifyingKey::from(world().vapid.public_key())
        .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature)
        .expect("signed by the host's VAPID key");
}

/// Signs `login` in as a person of their own, so no other test's browsers show.
fn person(login: &str) -> String {
    let code = format!("{login}-code");
    world().github.take_login(&code, login);
    sign_in(&code, "/settings")
}

pub(crate) const FIREFOX: &str =
    "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";
const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_2 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Mobile/15E148";

/// Turns push on in a browser that says it is `agent`, as the settings page does.
pub(crate) fn subscribe(cookie: &str, agent: &str, subscription: &Value) -> Answer {
    let origin = world().worker.url.clone();
    request(
        "POST",
        "/api/track/v1/push/browsers",
        &[
            ("Cookie", cookie),
            ("Origin", &origin),
            ("Content-Type", "application/json"),
            ("User-Agent", agent),
        ],
        Some(subscription.to_string().into_bytes()),
    )
}

/// The person's browsers and preferences.
fn listed(cookie: &str) -> Value {
    let answer = get("/api/track/v1/push", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    answer.json()
}

fn id_of(endpoint: &str) -> String {
    sha256(endpoint.as_bytes())[..32].to_owned()
}

pub(crate) fn anyone_reads_the_hosts_public_push_key() {
    let answer = get("/api/track/v1/push/key", &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let public = world().vapid.public_key().to_encoded_point(false);
    assert_eq!(
        answer.json(),
        json!({"key": URL_SAFE_NO_PAD.encode(public.as_bytes())}),
        "the key a browser subscribes with, uncompressed, base64url"
    );
}

pub(crate) fn a_browser_turns_push_on_and_off() {
    let cookie = person("pusher");
    let firefox = Subscriber::at("/push/pusher-firefox");
    let iphone = Subscriber::at("/push/pusher-iphone");
    let answer = subscribe(&cookie, FIREFOX, &firefox.json());
    assert_eq!(answer.status, 200, "{}", answer.text());
    let kept = answer.json();
    assert_eq!(
        kept["id"],
        id_of(&firefox.endpoint()),
        "named by its endpoint's hash"
    );
    assert_eq!(kept["name"], "Firefox", "named from its User-Agent");
    assert_eq!(
        kept["platform"], "Linux",
        "its platform from its User-Agent"
    );
    let added = kept["added"].as_i64().unwrap();
    assert_eq!(
        subscribe(&cookie, IPHONE, &iphone.json()).status,
        200,
        "a second browser turns push on"
    );

    // The same browser again keeps when it first turned push on.
    std::thread::sleep(Duration::from_millis(5));
    let again = subscribe(&cookie, FIREFOX, &firefox.json());
    assert_eq!(
        again.json()["added"],
        added,
        "a browser turned on again is the same one"
    );

    let list = listed(&cookie);
    assert_eq!(
        list["browsers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| (b["name"].as_str().unwrap(), b["platform"].as_str().unwrap()))
            .collect::<Vec<_>>(),
        [("Firefox", "Linux"), ("Home screen app", "iPhone")],
        "oldest first, each named from its User-Agent"
    );
    assert_eq!(
        list["off"],
        json!([]),
        "every kind pushes until told otherwise"
    );
    assert!(
        !list.to_string().contains("/push/pusher"),
        "the page never reads an endpoint back: {list}"
    );

    let id = id_of(&iphone.endpoint());
    let off = say(
        &cookie,
        &format!("/api/track/v1/push/browsers/{id}/off"),
        &json!({}),
    );
    assert_eq!(off.status, 200, "{}", off.text());
    assert_eq!(
        listed(&cookie)["browsers"].as_array().unwrap().len(),
        1,
        "one browser is left"
    );
    let again = say(
        &cookie,
        &format!("/api/track/v1/push/browsers/{id}/off"),
        &json!({}),
    );
    assert_eq!(again.status, 404, "{}", again.text());

    // Another person sees none of it.
    let other = person("bystander-push");
    assert_eq!(
        listed(&other)["browsers"],
        json!([]),
        "another person sees no browsers"
    );
    let off = say(
        &other,
        &format!(
            "/api/track/v1/push/browsers/{}/off",
            id_of(&firefox.endpoint())
        ),
        &json!({}),
    );
    assert_eq!(off.status, 404, "{}", off.text());
}

pub(crate) fn push_takes_only_a_push_service_and_real_keys() {
    let cookie = person("careful-pusher");
    let good = Subscriber::at("/push/careful").json();
    for endpoint in [
        "https://evil.example/collect",
        "http://fcm.googleapis.com/fcm/send/abc",
        "https://fcm.googleapis.com.evil.example/x",
        "javascript:alert(1)",
    ] {
        let mut bad = good.clone();
        bad["endpoint"] = json!(endpoint);
        let answer = subscribe(&cookie, FIREFOX, &bad);
        assert_eq!(answer.status, 400, "{endpoint}: {}", answer.text());
    }
    let mut short = good.clone();
    short["keys"]["auth"] = json!("c2hvcnQ");
    assert_eq!(
        subscribe(&cookie, FIREFOX, &short).status,
        400,
        "an auth of 5 bytes"
    );
    let mut flat = good.clone();
    flat["keys"]["p256dh"] = json!(URL_SAFE_NO_PAD.encode([7u8; 65]));
    assert_eq!(
        subscribe(&cookie, FIREFOX, &flat).status,
        400,
        "no uncompressed point"
    );
    let mut off_curve = good.clone();
    let mut point = [1u8; 65];
    point[0] = 4;
    off_curve["keys"]["p256dh"] = json!(URL_SAFE_NO_PAD.encode(point));
    assert_eq!(
        subscribe(&cookie, FIREFOX, &off_curve).status,
        400,
        "65 bytes that start with 4 but are no point on the curve"
    );

    let token = super::notes::cli_token("careful-pusher");
    let auth = format!("Bearer {token}");
    let origin = world().worker.url.clone();
    let answer = request(
        "POST",
        "/api/track/v1/push/browsers",
        &[
            ("Authorization", &auth),
            ("Origin", &origin),
            ("Content-Type", "application/json"),
        ],
        Some(good.to_string().into_bytes()),
    );
    assert_eq!(answer.status, 403, "never with a token: {}", answer.text());
    let answer = request(
        "POST",
        "/api/track/v1/push/browsers",
        &[("Cookie", &cookie), ("Content-Type", "application/json")],
        Some(good.to_string().into_bytes()),
    );
    assert_eq!(
        answer.status,
        403,
        "only from the app's page: {}",
        answer.text()
    );
    assert_eq!(
        get("/api/track/v1/push", &[]).status,
        401,
        "the list needs a sign in"
    );
    assert_eq!(
        listed(&cookie)["browsers"],
        json!([]),
        "nothing refused was kept"
    );
}

pub(crate) fn a_test_push_reaches_each_browser_encrypted_and_signed() {
    let cookie = person("tester");
    let first = Subscriber::at("/push/tester-1");
    let second = Subscriber::at("/push/tester-2");
    for subscriber in [&first, &second] {
        assert_eq!(
            subscribe(&cookie, FIREFOX, &subscriber.json()).status,
            200,
            "each browser turns push on"
        );
    }
    let answer = say(&cookie, "/api/track/v1/push/test", &json!({}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json(),
        json!({"sent": 2, "gone": 0, "failed": 0}),
        "both browsers took the test"
    );
    for subscriber in [&first, &second] {
        let received = fake_push().at(&subscriber.path);
        assert_eq!(received.len(), 1, "one push each");
        let push = &received[0];
        assert_eq!(
            push.header("Content-Encoding"),
            Some("aes128gcm"),
            "the payload is aes128gcm"
        );
        assert_eq!(
            push.header("TTL"),
            Some("60"),
            "a test is kept a minute at most"
        );
        assert_eq!(
            push.header("Urgency"),
            Some("normal"),
            "a test is of normal urgency"
        );
        assert_eq!(
            push.header("Topic"),
            Some("test"),
            "a later test replaces one not yet delivered"
        );
        let vapid = push.header("Authorization").unwrap();
        assert!(vapid.starts_with("vapid t="), "{vapid}");
        let public = world().vapid.public_key().to_encoded_point(false);
        assert!(
            vapid.ends_with(&format!(
                ", k={}",
                URL_SAFE_NO_PAD.encode(public.as_bytes())
            )),
            "{vapid}"
        );
        assert_eq!(
            subscriber.open(&push.body),
            json!({
                "kind": "show",
                "title": "Push works",
                "body": "This is how Fearlezz tells you something needs you.",
                "tag": "test",
                "url": "/settings",
                "later": false,
            }),
            "the test, decrypted with the browser's keys"
        );
    }
}

pub(crate) fn a_browser_its_push_service_says_is_gone_is_forgotten() {
    let cookie = person("leaver-push");
    let gone = Subscriber::at("/push/leaver-gone");
    let away = Subscriber::at("/push/leaver-away");
    fake_push().answer(&gone.path, 410);
    fake_push().answer(&away.path, 500);
    for subscriber in [&gone, &away] {
        assert_eq!(
            subscribe(&cookie, FIREFOX, &subscriber.json()).status,
            200,
            "each browser turns push on"
        );
    }
    let answer = say(&cookie, "/api/track/v1/push/test", &json!({}));
    assert_eq!(
        answer.json(),
        json!({"sent": 0, "gone": 1, "failed": 1}),
        "one gone, one failed"
    );
    let left: Vec<Value> = listed(&cookie)["browsers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["id"].clone())
        .collect();
    assert_eq!(
        left,
        [json!(id_of(&away.endpoint()))],
        "a 410 forgets the browser; a failure keeps it"
    );
}

pub(crate) fn which_kinds_push_is_kept() {
    let cookie = person("chooser");
    let answer = say(
        &cookie,
        "/api/track/v1/push/preferences",
        &json!({"off": ["look", "merge", "look"]}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json(),
        json!({"off": ["merge", "look"]}),
        "each once, in the inbox's order"
    );
    assert_eq!(
        listed(&cookie)["off"],
        json!(["merge", "look"]),
        "the kinds kept"
    );
    let answer = say(
        &cookie,
        "/api/track/v1/push/preferences",
        &json!({"off": ["news"]}),
    );
    assert_eq!(answer.status, 400, "{}", answer.text());
    assert_eq!(
        listed(&cookie)["off"],
        json!(["merge", "look"]),
        "a refusal keeps what was"
    );
}

pub(crate) fn the_service_worker_and_manifest_are_served_from_the_root() {
    let answer = get("/sw.js", &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(
        answer
            .header("Content-Type")
            .unwrap()
            .starts_with("text/javascript"),
        "{:?}",
        answer.header("Content-Type")
    );
    assert!(
        answer.text().contains("showNotification"),
        "the service worker shows pushes"
    );
    let answer = get("/manifest.webmanifest", &[]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.header("Content-Type"),
        Some("application/manifest+json"),
        "served as a manifest"
    );
    let manifest = answer.json();
    assert_eq!(
        manifest["display"], "standalone",
        "a phone opens it from its home screen"
    );
    assert_eq!(manifest["start_url"], "/", "it opens at the needs page");
    let cookie = person("manifest-reader");
    let page = get("/settings", &[("Accept", "text/html"), ("Cookie", &cookie)]);
    assert!(
        page.text()
            .contains(r#"<link rel="manifest" href="/manifest.webmanifest""#),
        "every page links the manifest"
    );
}

/// The open wait session `id` put in the inbox of the person whose browser session `cookie`
/// holds.
fn wait_of(cookie: &str, id: &str) -> Value {
    let answer = get("/api/track/v1/inbox", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let inbox = answer.json();
    let waits: Vec<Value> = inbox["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["waits"].as_array().unwrap().clone())
        .filter(|w| w["session"]["id"] == id)
        .collect();
    assert_eq!(waits.len(), 1, "one open wait of {id}: {inbox:#}");
    waits[0].clone()
}

/// The pushes `browser` got of the wait tagged `tag`, decrypted, once there are `count`.
pub(crate) fn pushes_of(browser: &Subscriber, tag: &str, count: usize) -> Vec<(Received, Value)> {
    eventually(|| {
        let pushes: Vec<(Received, Value)> = fake_push()
            .at(&browser.path)
            .into_iter()
            .map(|push| {
                let message = browser.open(&push.body);
                (push, message)
            })
            .filter(|(_, message)| message["tag"] == tag)
            .collect();
        if pushes.len() >= count {
            Ok(pushes)
        } else {
            Err(format!("{} pushes of {tag}, not {count}", pushes.len()))
        }
    })
}

/// A question as Claude Code puts it.
fn question(words: &str) -> Value {
    json!({
        "kind": "asked",
        "why": "input",
        "ask": {"words": words, "options": [{"label": "SQLite"}, {"label": "D1"}]},
    })
}

pub(crate) fn an_ask_pushes_the_persons_browser_and_its_answer_closes_the_push() {
    let cookie = person("asked-push");
    let browser = Subscriber::at("/push/asked");
    assert_eq!(
        subscribe(&cookie, FIREFOX, &browser.json()).status,
        200,
        "the browser turns push on"
    );
    let token = super::notes::cli_token("asked-push");
    let at = now_ms() - MINUTE;
    let started = json!({"kind": "started", "place": {"repository": "owner/pushed", "branch": "main", "folder": "pushed"}});
    sent(
        &token,
        &[
            signal("push-ask", 1, at, started),
            signal("push-ask", 2, at + 1000, question("Which store?")),
        ],
    );
    let wait = wait_of(&cookie, "push-ask");
    let tag = format!("wait-{}", wait["id"]);
    let pushes = pushes_of(&browser, &tag, 1);
    assert_eq!(pushes.len(), 1, "one push of the ask");
    let (push, message) = &pushes[0];
    assert_eq!(
        message,
        &json!({
            "kind": "show",
            "title": "Which store?",
            "body": "owner/pushed · Claude Code waits.",
            "tag": tag,
            "url": format!("/?ask={}", wait["id"]),
            "later": true,
        }),
        "what it asks, where and who waits, and Open going to its focus"
    );
    assert_eq!(
        push.header("Urgency"),
        Some("high"),
        "an ask that needs the person is urgent"
    );
    assert_eq!(
        push.header("Topic"),
        Some(tag.as_str()),
        "a later push of the same wait replaces one not yet delivered"
    );
    assert_eq!(
        push.header("TTL"),
        Some("86400"),
        "an ask is kept a day for a browser that is away"
    );

    let body = json!({"answer": "option", "index": 0, "version": wait["version"], "key": "push-ask-answer"});
    let answered = say(
        &cookie,
        &format!("/api/track/v1/waits/{}/answer", wait["id"]),
        &body,
    );
    assert_eq!(answered.status, 200, "{}", answered.text());
    let pushes = pushes_of(&browser, &tag, 2);
    assert_eq!(pushes.len(), 2, "one push closes it");
    let (push, message) = &pushes[1];
    assert_eq!(
        message,
        &json!({"kind": "close", "tag": tag}),
        "the notification goes once the ask is answered"
    );
    assert_eq!(
        push.header("Urgency"),
        Some("low"),
        "a close need not wake a phone"
    );
    assert_eq!(
        push.header("Topic"),
        Some(tag.as_str()),
        "a close replaces the ask when the ask was not yet delivered"
    );
}

pub(crate) fn only_an_ask_that_still_needs_the_person_pushes_a_kind_they_left_on() {
    let cookie = person("picky-push");
    let browser = Subscriber::at("/push/picky");
    let gone = Subscriber::at("/push/picky-gone");
    fake_push().answer(&gone.path, 404);
    for subscriber in [&browser, &gone] {
        assert_eq!(
            subscribe(&cookie, FIREFOX, &subscriber.json()).status,
            200,
            "each browser turns push on"
        );
    }
    let off = say(
        &cookie,
        "/api/track/v1/push/preferences",
        &json!({"off": ["permission"]}),
    );
    assert_eq!(off.status, 200, "{}", off.text());
    let token = super::notes::cli_token("picky-push");
    let at = now_ms() - MINUTE;
    sent(
        &token,
        &[
            signal("picky-allow", 1, at, asked("permission")),
            signal("picky-moved", 1, at, question("Which one?")),
            signal("picky-moved", 2, at + 500, kind("working")),
            signal("picky-ask", 1, at + 1000, question("Which store?")),
        ],
    );
    let wait = wait_of(&cookie, "picky-ask");
    let tag = format!("wait-{}", wait["id"]);
    pushes_of(&browser, &tag, 1);
    let all: Vec<Value> = fake_push()
        .at(&browser.path)
        .iter()
        .map(|push| browser.open(&push.body))
        .collect();
    assert_eq!(
        all.iter().map(|m| m["tag"].clone()).collect::<Vec<_>>(),
        [json!(tag)],
        "a permission is off and an ask moved on in the same batch: only the question pushes: {all:#?}"
    );
    let left: Vec<Value> = listed(&cookie)["browsers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["id"].clone())
        .collect();
    assert_eq!(
        left,
        [json!(id_of(&browser.endpoint()))],
        "a browser its push service no longer knows is forgotten"
    );
}
