//! `fearlezz-companion sync`: the journal's unsent signals go to the person's space on the
//! proof host, once each, with the proving CLI's sign in.

mod common;

use std::collections::BTreeSet;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::{Host, Machine};
use serde_json::{Value, json};

fn prompt(m: &Machine, session: &str) {
    let dir = m.dir.path().join("plain");
    std::fs::create_dir_all(&dir).unwrap();
    m.hook(
        "claude-code",
        &json!({ "session_id": session, "cwd": dir, "hook_event_name": "UserPromptSubmit", "prompt": "p" }),
    );
}

fn sync_once(m: &Machine, host: &Host) -> std::process::Output {
    m.cmd()
        .args(["sync", "--once"])
        .env("FEARLEZZ_HOST", &host.url)
        .output()
        .unwrap()
}

#[test]
fn sync_sends_the_unsent_signals_as_a_batch_with_the_sign_in() {
    let m = Machine::new();
    let host = Host::start();
    prompt(&m, "a");
    prompt(&m, "a");
    prompt(&m, "b");
    m.sign_in(&host.url, "tok-123");

    let out = sync_once(&m, &host);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let requests = host.requests();
    assert_eq!(requests.len(), 1);
    let r = &requests[0];
    assert_eq!(r.method, "POST");
    assert_eq!(r.path, "/api/track/v1/signals");
    assert_eq!(r.header("authorization"), Some("Bearer tok-123"));
    assert!(
        r.header("user-agent")
            .unwrap()
            .starts_with("fearlezz-companion/")
    );
    let sent: Vec<Value> = r.json()["signals"].as_array().unwrap().clone();
    assert_eq!(sent, m.journal());
    assert_eq!(
        r.json().as_object().unwrap().len(),
        1,
        "a batch holds only its signals"
    );

    // Nothing new: nothing sent.
    assert!(sync_once(&m, &host).status.success());
    assert_eq!(host.requests().len(), 1);
}

#[test]
fn a_failed_send_is_sent_again_and_nothing_twice() {
    let m = Machine::new();
    let host = Host::start();
    prompt(&m, "a");
    prompt(&m, "a");
    m.sign_in(&host.url, "tok");
    assert!(sync_once(&m, &host).status.success());

    // These hooks name no host, so they start no sync of their own.
    prompt(&m, "a");
    prompt(&m, "b");
    host.answer(&[500]);
    let failed = sync_once(&m, &host);
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("500"));
    assert!(sync_once(&m, &host).status.success());

    let requests = host.requests();
    assert_eq!(requests.len(), 3);
    // What the host accepted (the first and the third call) holds every signal once.
    let mut kept: Vec<(String, u64)> = Vec::new();
    for (i, r) in requests.iter().enumerate() {
        if i == 1 {
            continue;
        }
        for s in r.json()["signals"].as_array().unwrap() {
            kept.push((
                s["session"]["id"].as_str().unwrap().to_owned(),
                s["n"].as_u64().unwrap(),
            ));
        }
    }
    let unique: BTreeSet<_> = kept.iter().cloned().collect();
    assert_eq!(kept.len(), unique.len(), "sent twice: {kept:?}");
    assert_eq!(
        unique,
        BTreeSet::from([
            ("a".into(), 1),
            ("a".into(), 2),
            ("a".into(), 3),
            ("b".into(), 1)
        ])
    );
}

#[test]
fn without_a_sign_in_nothing_is_sent_and_the_journal_is_kept() {
    let m = Machine::new();
    let host = Host::start();
    prompt(&m, "a");
    let out = sync_once(&m, &host);
    assert!(out.status.success());
    assert!(host.requests().is_empty());
    assert_eq!(m.journal().len(), 1);
}

#[test]
fn a_sign_in_the_host_refuses_keeps_every_signal_unsent() {
    let m = Machine::new();
    let host = Host::start();
    prompt(&m, "a");
    m.sign_in(&host.url, "expired");
    host.answer(&[401]);
    let out = sync_once(&m, &host);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("fearlezz setup login"));

    // Until the sign in changes, hooks start no sync that would be refused again.
    let started = Instant::now();
    hook_naming(&m, &host, "a");
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(host.requests().len(), 1);

    m.sign_in(&host.url, "fresh");
    hook_naming(&m, &host, "a");
    while host.requests().len() < 2 {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "no sync started"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let requests = host.requests();
    assert_eq!(requests[1].header("authorization"), Some("Bearer fresh"));
    assert_eq!(requests[1].json()["signals"].as_array().unwrap().len(), 3);
    sign_out(&m);
}

/// A hook that names the fake host, so it starts a sync when signed in.
fn hook_naming(m: &Machine, host: &Host, session: &str) {
    let dir = m.dir.path().join("plain");
    std::fs::create_dir_all(&dir).unwrap();
    let payload =
        json!({ "session_id": session, "cwd": dir, "hook_event_name": "UserPromptSubmit" });
    let out = m.hook_with("codex", payload.to_string().as_bytes(), |c| {
        c.env("FEARLEZZ_HOST", &host.url);
    });
    common::assert_quiet(&out);
}

/// Signs out, which ends a background sync at its next look.
fn sign_out(m: &Machine) {
    std::fs::remove_file(m.dir.path().join("config/fearlezz/logins.json")).unwrap();
}

#[test]
fn a_signal_the_host_rejects_is_passed_over_and_holds_up_nothing() {
    let m = Machine::new();
    let host = Host::start();
    prompt(&m, "a");
    prompt(&m, "bad");
    prompt(&m, "c");
    m.sign_in(&host.url, "tok");
    host.reject_session("bad");
    let out = sync_once(&m, &host);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut kept = Vec::new();
    for r in host.requests() {
        let ids: Vec<String> = r.json()["signals"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["session"]["id"].as_str().unwrap().to_owned())
            .collect();
        if !ids.iter().any(|id| id == "bad") {
            kept.extend(ids);
        }
    }
    assert_eq!(kept, ["a", "c"]);
    let calls = host.requests().len();
    assert!(sync_once(&m, &host).status.success());
    assert_eq!(host.requests().len(), calls, "nothing left to send");
}

#[test]
fn sent_signals_older_than_a_week_are_trimmed() {
    let m = Machine::new();
    let host = Host::start();
    let now = i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap();
    let day = 24 * 60 * 60 * 1000;
    std::fs::create_dir_all(m.state()).unwrap();
    let line = |id: &str, at: i64| {
        json!({ "session": { "agent": "codex", "id": id }, "n": 1, "at": at, "kind": "started" })
            .to_string()
    };
    let journal = [
        line("old", now - 8 * day),
        line("recent", now - day),
        String::new(),
    ]
    .join("\n");
    std::fs::write(m.state().join("journal.jsonl"), journal).unwrap();
    m.sign_in(&host.url, "tok");

    assert!(sync_once(&m, &host).status.success());
    assert_eq!(
        host.requests()[0].json()["signals"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let left: Vec<Value> = m.journal();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["session"]["id"], "recent");

    // What was trimmed stays sent; what comes after still goes.
    prompt(&m, "z");
    assert!(sync_once(&m, &host).status.success());
    let last = host.requests().last().unwrap().json();
    assert_eq!(last["signals"].as_array().unwrap().len(), 1);
    assert_eq!(last["signals"][0]["session"]["id"], "z");
}

#[test]
fn a_hook_starts_a_sync_when_signed_in() {
    let m = Machine::new();
    let host = Host::start();
    m.sign_in(&host.url, "tok");
    let dir = m.dir.path().join("plain");
    std::fs::create_dir_all(&dir).unwrap();
    let payload = json!({ "session_id": "s", "cwd": dir, "hook_event_name": "SessionStart" });
    let started = Instant::now();
    let out = m.hook_with("codex", payload.to_string().as_bytes(), |c| {
        c.env("FEARLEZZ_HOST", &host.url);
    });
    common::assert_quiet(&out);
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the hook waited for its sync"
    );
    while host.requests().is_empty() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "no sync started"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(
        host.requests()[0].json()["signals"][0]["session"]["id"],
        "s"
    );
    sign_out(&m);
}
