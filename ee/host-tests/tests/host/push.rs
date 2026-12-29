//! Browser push: what the host sends a push service. The payload is encrypted as RFC 8291
//! says (aes128gcm), and every send carries a VAPID header (RFC 8292) signed with the host's
//! own P-256 key, the `VAPID_KEY` secret. A work that starts to wait for a person pushes each
//! of their browsers once, tagged by the work, and a push closes it once nothing of it waits for
//! them any more.

use p256::ecdsa::signature::Verifier as _;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::elliptic_curve::sec1::ToEncodedPoint as _;

use super::fake_push::{Received, Subscriber, fake_push};
use super::*;

/// What the person sends to `path`, as the app's page sends it.
fn say(cookie: &str, path: &str, body: &Value) -> Answer {
    super::admin::tool(path, cookie, body)
}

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
        "/api/v2/push/browsers",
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
    let answer = get("/api/v2/push", &[("Cookie", cookie)]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        (
            answer.header("content-type"),
            answer.header("cache-control")
        ),
        (Some("application/json"), Some("no-store")),
        "after Back a page never shows what was kept before, or for who was signed in before"
    );
    answer.json()
}

fn id_of(endpoint: &str) -> String {
    sha256(endpoint.as_bytes())[..32].to_owned()
}

pub(crate) fn anyone_reads_the_hosts_public_push_key() {
    let answer = get("/api/v2/push/key", &[]);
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
        &format!("/api/v2/push/browsers/{id}/off"),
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
        &format!("/api/v2/push/browsers/{id}/off"),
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
        &format!("/api/v2/push/browsers/{}/off", id_of(&firefox.endpoint())),
        &json!({}),
    );
    assert_eq!(off.status, 404, "{}", off.text());

    // Someone else who turns push on in the same browser takes it over: it never shows both
    // people's notifications.
    let taken = subscribe(&other, FIREFOX, &firefox.json());
    assert_eq!(taken.status, 200, "{}", taken.text());
    assert_eq!(
        listed(&cookie)["browsers"],
        json!([]),
        "the browser is the other person's now"
    );
    assert_eq!(
        listed(&other)["browsers"].as_array().unwrap().len(),
        1,
        "and only theirs"
    );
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
        "/api/v2/push/browsers",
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
        "/api/v2/push/browsers",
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
        get("/api/v2/push", &[]).status,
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
    let answer = say(&cookie, "/api/v2/push/test", &json!({}));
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
                "alert": true,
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
    let answer = say(&cookie, "/api/v2/push/test", &json!({}));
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
        "/api/v2/push/preferences",
        &json!({"off": ["look", "merge", "look"]}),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.json(),
        json!({"off": ["merge", "look"]}),
        "each once, in the order pages show them"
    );
    assert_eq!(
        listed(&cookie)["off"],
        json!(["merge", "look"]),
        "the kinds kept"
    );
    let answer = say(
        &cookie,
        "/api/v2/push/preferences",
        &json!({"off": ["news"]}),
    );
    assert_eq!(answer.status, 400, "{}", answer.text());
    assert_eq!(
        listed(&cookie)["off"],
        json!(["merge", "look"]),
        "a refusal keeps what was"
    );
    let answer = say(&cookie, "/api/v2/push/preferences", &json!({"off": []}));
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(listed(&cookie)["off"], json!([]), "every kind pushes again");
}

/// The page sends the ticks that still wait as it is put away, beside the save it has out. The
/// host may then end the earlier one last, with nobody left on the page to send the newer again.
pub(crate) fn choices_sent_as_the_page_goes_outlast_an_earlier_save_that_ends_last() {
    let cookie = person("push-leaver");
    let mut browser = browser::Browser::start();
    browser.sign_in(&world().worker.url, &cookie);
    browser.open(&format!("{}/settings", world().worker.url));
    browser.wait_for("!!document.querySelector(\"[data-kind='look'] input:not([disabled])\")");
    // What the page saves goes no further, so this test says which of it the host ends last.
    browser.eval(
        "window.saves = []; const ask = window.fetch.bind(window); \
         window.fetch = (path, init) => String(path).endsWith('/push/preferences') \
           ? (window.saves.push(JSON.parse(init.body)), new Promise(() => {})) : ask(path, init); true",
    );
    browser.eval("document.querySelector(\"[data-kind='look'] label\").click()");
    browser.wait_for("window.saves.length === 1");
    browser.eval("document.querySelector(\"[data-kind='merge'] label\").click()");
    browser.eval(
        "Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => 'hidden' }); \
         document.dispatchEvent(new Event('visibilitychange'))",
    );
    browser.wait_for("window.saves.length === 2");
    let saves = browser.eval("window.saves");
    drop(browser);
    assert_eq!(saves[0]["off"], json!(["look"]), "{saves:#}");
    assert_eq!(saves[1]["off"], json!(["look", "merge"]), "{saves:#}");

    for save in [&saves[1], &saves[0]] {
        let answer = say(&cookie, "/api/v2/push/preferences", save);
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(
            answer.json(),
            json!({"off": ["merge", "look"]}),
            "it answers what is kept"
        );
    }
    assert_eq!(
        listed(&cookie)["off"],
        json!(["merge", "look"]),
        "the newest choices stand"
    );
}

/// Saves of other pages and browsers count as they come, and so does one that says no turn, as
/// pages opened before there were turns send it.
pub(crate) fn only_an_earlier_save_of_the_same_page_comes_too_late() {
    let cookie = person("push-two-pages");
    let (one, other) = ("1".repeat(32), "2".repeat(32));
    let save = |cookie: &str, off: Value, turn: Option<(&str, u32)>| {
        let mut body = json!({"off": off});
        if let Some((page, n)) = turn {
            body["turn"] = json!({"page": page, "n": n});
        }
        let answer = say(cookie, "/api/v2/push/preferences", &body);
        assert_eq!(answer.status, 200, "{}", answer.text());
        assert_eq!(
            answer.json()["off"],
            listed(cookie)["off"],
            "it answers what is kept"
        );
        answer.json()["off"].clone()
    };
    let look = json!(["look"]);
    let merge = json!(["merge"]);
    assert_eq!(
        save(&cookie, look.clone(), Some((&one, 2))),
        look,
        "the first save counts"
    );
    assert_eq!(
        save(&cookie, merge.clone(), Some((&other, 1))),
        merge,
        "another page's save is newer, whatever its number"
    );
    assert_eq!(
        save(&cookie, json!([]), Some((&one, 1))),
        merge,
        "too late, also once another page saved since"
    );
    assert_eq!(
        save(&cookie, look.clone(), Some((&one, 2))),
        merge,
        "a save that arrives twice counts once"
    );
    assert_eq!(
        save(&cookie, look.clone(), Some((&one, 3))),
        look,
        "the next save of the same page counts"
    );
    assert_eq!(save(&cookie, merge.clone(), None), merge, "no turn");
    let someone = person("push-same-page");
    assert_eq!(
        save(&someone, look.clone(), Some((&one, 1))),
        look,
        "turns are the person's own"
    );

    for turn in [
        json!({"page": "a page", "n": 9}),
        json!({"page": one, "n": -1}),
        json!({"page": one}),
    ] {
        let answer = say(
            &cookie,
            "/api/v2/push/preferences",
            &json!({"off": [], "turn": turn}),
        );
        assert_eq!(answer.status, 400, "{turn}: {}", answer.text());
    }
    assert_eq!(listed(&cookie)["off"], merge, "a refusal keeps what was");
}

/// A page loaded in the tab of one that is gone says so with its save, and a save of the one before
/// that is still on its way then changes nothing, for that person alone.
pub(crate) fn a_save_of_a_page_left_behind_comes_too_late_once_the_next_page_saved() {
    let cookie = person("push-left-page");
    let someone = person("push-left-page-too");
    let [left, next, other] = ["7", "8", "9"].map(|digit| digit.repeat(32));
    let send = |cookie: &str, off: &[&str], turn: Value| {
        say(
            cookie,
            "/api/v2/push/preferences",
            &json!({"off": off, "turn": turn}),
        )
    };
    let save = |cookie: &str, off: &[&str], turn: Value| {
        let answer = send(cookie, off, turn);
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json()["off"].clone()
    };
    save(&cookie, &["look"], json!({"page": left, "n": 1}));
    assert_eq!(
        save(
            &cookie,
            &["merge"],
            json!({"page": next, "n": 1, "after": [left]})
        ),
        json!(["merge"]),
        "the page that came after counts"
    );
    for n in [2, 3] {
        assert_eq!(
            save(&cookie, &["look"], json!({"page": left, "n": n})),
            json!(["merge"]),
            "a save of the page left behind comes too late"
        );
    }
    assert_eq!(
        save(&cookie, &["accept"], json!({"page": other, "n": 1})),
        json!(["accept"]),
        "a page in another tab counts as it comes"
    );
    assert_eq!(
        save(&someone, &["look"], json!({"page": left, "n": 2})),
        json!(["look"]),
        "it ends the person's own pages only"
    );
    let many: Vec<String> = (0..17).map(|page| format!("{page:032x}")).collect();
    for after in [json!([next]), json!(["a page"]), json!(many)] {
        let answer = send(&cookie, &[], json!({"page": next, "n": 9, "after": after}));
        assert_eq!(answer.status, 400, "{after}: {}", answer.text());
    }
    assert_eq!(
        listed(&cookie)["off"],
        json!(["accept"]),
        "a refusal keeps what was"
    );
}

/// A page's last turn is kept for a day after it came, then cleared by the person's next save, so
/// pages long gone leave no rows behind.
pub(crate) fn turns_older_than_a_day_go_with_the_persons_next_save() {
    let cookie = person("push-old-pages");
    let someone = person("push-old-page-too");
    let [old, recent, new, theirs] = ["3", "4", "5", "6"].map(|digit| digit.repeat(32));
    let save = |cookie: &str, page: &str, n: u32, off: Value| {
        let body = json!({"off": off, "turn": {"page": page, "n": n}});
        let answer = say(cookie, "/api/v2/push/preferences", &body);
        assert_eq!(answer.status, 200, "{}", answer.text());
        answer.json()["off"].clone()
    };
    let kept = || -> Vec<Value> {
        world()
            .worker
            .query(&format!(
                "SELECT page FROM choice_turns \
                 WHERE page IN ('{old}', '{recent}', '{new}', '{theirs}') ORDER BY page"
            ))
            .into_iter()
            .map(|row| row["page"].clone())
            .collect()
    };
    save(&cookie, &old, 2, json!(["look"]));
    save(&cookie, &recent, 2, json!(["merge"]));
    save(&someone, &theirs, 2, json!(["look"]));
    for (page, hours) in [(&old, 25), (&theirs, 25), (&recent, 23)] {
        world().worker.sql(&format!(
            "UPDATE choice_turns SET at = at - {hours} * 3600000 WHERE page = '{page}'"
        ));
    }
    assert_eq!(
        json!(kept()),
        json!([old, recent, theirs]),
        "time alone clears nothing"
    );

    save(&cookie, &new, 1, json!(["accept"]));
    assert_eq!(
        json!(kept()),
        json!([recent, new, theirs]),
        "only the person's own, once a day old"
    );
    assert_eq!(
        save(&cookie, &recent, 1, json!([])),
        json!(["accept"]),
        "an earlier save of a page within the day still comes too late"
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

/// The pushes `browser` got of the notification tagged `tag`, decrypted, once there are `count`.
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

/// Pull request `number` of `owner/pushes` as a webhook of `action` says it, opened by `author`
/// when GitHub names one.
fn pull(action: &str, number: u64, branch: &str, head: &str, author: Option<&str>) -> Value {
    json!({
        "action": action,
        "number": number,
        "pull_request": {
            "number": number,
            "title": format!("Change {number}"),
            "html_url": format!("https://github.com/owner/pushes/pull/{number}"),
            "head": {"sha": head, "ref": branch, "repo": {"full_name": "owner/pushes"}},
            "base": {"ref": "main", "repo": {"full_name": "owner/pushes"}},
            "user": author.map(|login| json!({"login": login})),
        },
        "repository": {"full_name": "owner/pushes"},
        "installation": {"id": 42},
    })
}

/// Proves `head` of pull request `number` with one still that changed into `after`, so a picture
/// waits for a look; answers its run.
fn waits_for_a_look(number: u64, branch: &str, head: &str, run: u64, after: &[u8]) -> String {
    let job = Job::pull("owner/pushes", number, branch).at(head, run);
    let (look, files) = one_still(b"push before", after);
    proven(&job, &look, &files, &json!({}))
}

/// The tag of the notification of pull request `number`'s work.
fn tag_of(number: u64) -> String {
    let rows = world().worker.query(&format!(
        "SELECT id FROM works WHERE repo = 'owner/pushes' AND pull = {number}"
    ));
    format!("work-{}", rows[0]["id"].as_str().unwrap())
}

/// The messages alone of the pushes `browser` got of `tag`, once there are `count`.
fn messages(browser: &Subscriber, tag: &str, count: usize) -> Vec<Value> {
    pushes_of(browser, tag, count)
        .into_iter()
        .map(|(_, message)| message)
        .collect()
}

/// Wakes the room of pull request `number`, which looks again at what its work asks.
pub(crate) fn room_wakes(number: u64) {
    let work = format!("repo = 'owner/pushes' AND pull = {number}");
    overdue_where(&work);
    let swept = Sweep::hold().run();
    assert_eq!(swept.status, 200, "{}", swept.text());
    observed_where(&work);
}

pub(crate) fn a_work_that_waits_tells_its_author_once_until_it_is_handled() {
    let author = person("push-author");
    let mate = person("push-mate");
    let browser = Subscriber::at("/push/author");
    let gone = Subscriber::at("/push/author-gone");
    let mates = Subscriber::at("/push/author-mate");
    fake_push().answer(&gone.path, 404);
    for (cookie, subscriber) in [(&author, &browser), (&author, &gone), (&mate, &mates)] {
        let answer = subscribe(cookie, FIREFOX, &subscriber.json());
        assert_eq!(answer.status, 200, "{}", answer.text());
    }
    let first = commit("b801");
    webhook(
        "pull_request",
        &pull("opened", 801, "push/once", &first, Some("push-author")),
    );
    let run = waits_for_a_look(801, "push/once", &first, 801, b"push after one");
    let tag = tag_of(801);
    let pushes = pushes_of(&browser, &tag, 1);
    let (push, message) = &pushes[0];
    let words = message["body"].as_str().unwrap();
    assert!(
        words.starts_with("owner/pushes #801 · "),
        "where it waits and why: {message:#}"
    );
    assert_eq!(
        message,
        &json!({
            "kind": "show",
            "title": "Look at “Change 801”",
            "body": words,
            "tag": tag,
            "url": "/owner/pushes/pull/801#review",
            "later": true,
            "alert": true,
        }),
        "what to do with which change, and Open leading into the review"
    );
    assert_eq!(push.header("Urgency"), Some("high"), "it needs the person");
    assert_eq!(push.header("TTL"), Some("86400"), "kept a day");
    let topic = push.header("Topic").expect("a topic");
    assert!(
        topic.len() <= 32,
        "RFC 8030 takes a topic of at most 32 characters: {topic}"
    );
    let left = listed(&author);
    assert_eq!(
        left["browsers"].as_array().unwrap().len(),
        1,
        "a browser its push service no longer knows is forgotten: {left:#}"
    );

    // Its room looking again tells nobody again.
    room_wakes(801);
    assert_eq!(messages(&browser, &tag, 1).len(), 1, "told once");

    // Every picture looked at: the same notification now asks for the merge, without a sound.
    let given = super::say(
        &run,
        "verdicts",
        Some(&author),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(given.status, 201, "{}", given.text());
    let merge = messages(&browser, &tag, 2)[1].clone();
    assert_eq!(merge["title"], "Merge “Change 801”?", "{merge:#}");
    assert_eq!(merge["url"], "/owner/pushes/pull/801", "{merge:#}");
    assert_eq!(merge["alert"], false, "it waited already: {merge:#}");

    // A push hands it back to CI, so nothing waits; proven again it waits anew.
    let second = commit("b802");
    webhook(
        "pull_request",
        &pull(
            "synchronize",
            801,
            "push/once",
            &second,
            Some("push-author"),
        ),
    );
    let pushes = pushes_of(&browser, &tag, 3);
    let (push, message) = &pushes[2];
    assert_eq!(message, &json!({"kind": "close", "tag": tag}), "handled");
    assert_eq!(push.header("Urgency"), Some("low"), "no reason to wake");
    assert_eq!(
        push.header("Topic"),
        Some(topic),
        "a close replaces an ask not yet delivered"
    );
    waits_for_a_look(801, "push/once", &second, 802, b"push after two");
    let again = messages(&browser, &tag, 4)[3].clone();
    assert_eq!(again["title"], "Look at “Change 801”", "{again:#}");
    assert_eq!(again["alert"], true, "it waits anew: {again:#}");

    // Closed on GitHub, it waits for nobody.
    webhook(
        "pull_request",
        &pull("closed", 801, "push/once", &second, Some("push-author")),
    );
    let all = messages(&browser, &tag, 5);
    assert_eq!(all[4]["kind"], "close", "{all:#?}");
    assert_eq!(all.len(), 5, "one push per change: {all:#?}");
    assert!(
        messages(&mates, &tag, 0).is_empty(),
        "its author was told, so nobody else is"
    );
}

pub(crate) fn a_push_no_browser_took_is_sent_again() {
    let author = person("push-again");
    let mate = person("push-mate");
    let browser = Subscriber::at("/push/again");
    let mates = Subscriber::at("/push/again-mate");
    fake_push().answer(&browser.path, 500);
    for (cookie, subscriber) in [(&author, &browser), (&mate, &mates)] {
        let answer = subscribe(cookie, FIREFOX, &subscriber.json());
        assert_eq!(answer.status, 200, "{}", answer.text());
    }
    let head = commit("b830");
    webhook(
        "pull_request",
        &pull("opened", 830, "push/again", &head, Some("push-again")),
    );
    waits_for_a_look(830, "push/again", &head, 830, b"push after again");
    let tag = tag_of(830);
    let refused = messages(&browser, &tag, 1).len();
    fake_push().answer(&browser.path, 201);
    room_wakes(830);
    let all = messages(&browser, &tag, refused + 1);
    let last = all.last().unwrap();
    assert_eq!(last["title"], "Look at “Change 830”", "{last:#}");
    assert_eq!(last["alert"], true, "they never heard it: {last:#}");
    room_wakes(830);
    assert_eq!(
        messages(&browser, &tag, 1).len(),
        all.len(),
        "once it was taken, never again"
    );
    assert!(
        messages(&mates, &tag, 0).is_empty(),
        "its author still has a browser, so nobody else is told"
    );
}

pub(crate) fn an_author_whose_last_browser_is_gone_hands_it_to_the_others_at_once() {
    let author = person("push-left");
    let mate = person("push-mate");
    let gone = Subscriber::at("/push/left");
    let mates = Subscriber::at("/push/left-mate");
    fake_push().answer(&gone.path, 410);
    for (cookie, subscriber) in [(&author, &gone), (&mate, &mates)] {
        let answer = subscribe(cookie, FIREFOX, &subscriber.json());
        assert_eq!(answer.status, 200, "{}", answer.text());
    }
    let head = commit("b840");
    webhook(
        "pull_request",
        &pull("opened", 840, "push/left", &head, Some("push-left")),
    );
    waits_for_a_look(840, "push/left", &head, 840, b"push after left");
    let tag = tag_of(840);
    messages(&gone, &tag, 1);
    // Nothing wakes the room here: it settles it by itself.
    let told = messages(&mates, &tag, 1)[0].clone();
    assert_eq!(told["title"], "Look at “Change 840”", "{told:#}");
}

pub(crate) fn an_author_who_turned_a_kind_off_hands_it_to_nobody() {
    let author = person("push-silent");
    let mate = person("push-mate");
    let browser = Subscriber::at("/push/silent");
    let mates = Subscriber::at("/push/silent-mate");
    for (cookie, subscriber) in [(&author, &browser), (&mate, &mates)] {
        let answer = subscribe(cookie, FIREFOX, &subscriber.json());
        assert_eq!(answer.status, 200, "{}", answer.text());
    }
    let quiet = say(
        &author,
        "/api/v2/push/preferences",
        &json!({"off": ["look"]}),
    );
    assert_eq!(quiet.status, 200, "{}", quiet.text());
    let head = commit("b820");
    webhook(
        "pull_request",
        &pull("opened", 820, "push/silent", &head, Some("push-silent")),
    );
    let run = waits_for_a_look(820, "push/silent", &head, 820, b"push after silent");
    let tag = tag_of(820);
    // Once the room kept that a look waits, it settled whom to tell of it on that same alarm.
    room_wakes(820);
    let given = super::say(
        &run,
        "verdicts",
        Some(&author),
        &[],
        &looks_right("card/light.png"),
    );
    assert_eq!(given.status, 201, "{}", given.text());
    let first = messages(&browser, &tag, 1)[0].clone();
    assert_eq!(
        first["title"], "Merge “Change 820”?",
        "the first they hear of it is what they left on: {first:#}"
    );
    assert_eq!(first["alert"], true, "nothing was shown before: {first:#}");
    assert!(
        messages(&mates, &tag, 0).is_empty(),
        "the author can act, so nobody else is told of the look they turned off"
    );
}

pub(crate) fn a_work_nobody_can_be_told_as_author_tells_everyone_who_may_act() {
    let people = ["push-mate", "push-admin", "push-reader"].map(|login| {
        let cookie = person(login);
        let browser = Subscriber::at(&format!("/push/all-{login}"));
        let answer = subscribe(&cookie, FIREFOX, &browser.json());
        assert_eq!(answer.status, 200, "{}", answer.text());
        (cookie, browser)
    });
    let [(_, mate), (admin_cookie, admin), (_, reader)] = &people;
    let quiet = say(
        admin_cookie,
        "/api/v2/push/preferences",
        &json!({"off": ["look"]}),
    );
    assert_eq!(quiet.status, 200, "{}", quiet.text());

    // Opened by someone who may not merge here.
    let head = commit("b810");
    webhook(
        "pull_request",
        &pull("opened", 810, "push/all", &head, Some("stranger")),
    );
    waits_for_a_look(810, "push/all", &head, 810, b"push after all");
    let look = tag_of(810);
    assert_eq!(
        messages(mate, &look, 1)[0]["title"],
        "Look at “Change 810”",
        "whoever may look is told"
    );

    // A weaker proof waits for an admin alone.
    let head = commit("b811");
    webhook(
        "pull_request",
        &pull("opened", 811, "push/weaker", &head, Some("stranger")),
    );
    let job = Job::pull("owner/pushes", 811, "push/weaker").at(&head, 811);
    let run = job.open(&["tests"]);
    let answer = job.close_with(&run.id, &[entry("tests", "passed")], &[], &[], &weakened());
    assert_eq!(answer.status, 200, "{}", answer.text());
    let weaker = tag_of(811);
    assert_eq!(
        messages(admin, &weaker, 1)[0]["title"],
        "Accept “Change 811”?",
        "the admin is told of the weaker proof"
    );
    assert!(
        messages(admin, &look, 0).is_empty(),
        "never of a kind they turned off"
    );
    assert!(
        messages(mate, &weaker, 0).is_empty(),
        "who may not accept is not told"
    );
    for tag in [&look, &weaker] {
        assert!(
            messages(reader, tag, 0).is_empty(),
            "who may only read is told nothing"
        );
    }
}
