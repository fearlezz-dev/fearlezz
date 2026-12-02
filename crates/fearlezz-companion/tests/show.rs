//! `fearlezz-companion show`: the last signals exactly as they would be sent, so a person can
//! check what leaves the machine.

mod common;

use common::Machine;
use serde_json::{Value, json};

#[test]
fn show_prints_the_last_signals_as_the_batch_that_would_be_sent() {
    let m = Machine::new();
    let dir = m.dir.path().join("plain");
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..25 {
        m.hook(
            "codex",
            &json!({ "session_id": "s", "cwd": dir, "hook_event_name": "UserPromptSubmit", "prompt": i.to_string() }),
        );
    }
    let out = m.cmd().arg("show").output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let end = text.find("\n}\n").unwrap() + 2;
    let batch: Value = serde_json::from_str(text.get(..end).unwrap()).unwrap();
    let signals = batch["signals"].as_array().unwrap();
    assert_eq!(signals.len(), 20);
    assert_eq!(signals[0]["n"], 6);
    assert_eq!(signals[19], m.journal()[24]);
    assert!(text.contains("25 signals"), "{text}");
    assert!(text.contains("not signed in"), "{text}");
    assert!(text.lines().last().unwrap().starts_with("next: "));

    let out = m.cmd().args(["show", "--last", "2"]).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let end = text.find("\n}\n").unwrap() + 2;
    let batch: Value = serde_json::from_str(text.get(..end).unwrap()).unwrap();
    assert_eq!(batch["signals"].as_array().unwrap().len(), 2);
}

#[test]
fn show_names_the_sign_in_without_its_token() {
    let m = Machine::new();
    m.sign_in("https://fearlezz.seamlezz.com", "tok-secret");
    let out = m.cmd().arg("show").output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("octo"), "{text}");
    assert!(!text.contains("tok-secret"));
}
