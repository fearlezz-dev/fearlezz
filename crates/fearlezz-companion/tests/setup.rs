//! `fearlezz-companion setup`: the hook entries for each agent tool, printed, and with
//! `--write` merged into the tool's own settings without touching anything else there.

mod common;

use common::Machine;
use serde_json::{Value, json};

const CLAUDE_EVENTS: [&str; 11] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "Notification",
    "Stop",
    "SubagentStart",
    "SubagentStop",
    "SessionEnd",
];

const CODEX_EVENTS: [&str; 11] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "Stop",
    "SubagentStart",
    "SubagentStop",
    "SessionEnd",
    "Interrupt",
];

fn read(path: &std::path::Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn ours(settings: &Value, event: &str, agent: &str) -> usize {
    settings["hooks"][event]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["hooks"].as_array().unwrap())
        .filter(|h| h["command"] == format!("fearlezz-companion hook {agent}"))
        .count()
}

#[test]
fn setup_prints_the_entries_and_writes_nothing() {
    let m = Machine::new();
    let out = m.cmd().arg("setup").output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("fearlezz-companion hook claude-code"));
    assert!(text.contains("fearlezz-companion hook codex"));
    assert!(text.contains(".claude/settings.json"));
    assert!(text.contains(".codex/hooks.json"));
    assert!(
        text.contains("managed"),
        "says what to do where agent settings are managed"
    );
    assert!(text.lines().last().unwrap().starts_with("next: "));
    assert!(!m.home().join(".claude").exists());
    assert!(!m.home().join(".codex").exists());
}

#[test]
fn setup_write_merges_the_entries_once_and_keeps_every_other_one() {
    let m = Machine::new();
    let claude = m.home().join(".claude/settings.json");
    let codex = m.home().join(".codex/hooks.json");
    std::fs::create_dir_all(claude.parent().unwrap()).unwrap();
    std::fs::create_dir_all(codex.parent().unwrap()).unwrap();
    let other = json!({ "type": "command", "command": "atuin hook claude-code" });
    std::fs::write(
        &claude,
        serde_json::to_string_pretty(&json!({
            "model": "opus",
            "hooks": { "PreToolUse": [{ "matcher": "^Bash$", "hooks": [other] }] },
            "permissions": { "allow": ["Bash(ls)"] }
        }))
        .unwrap(),
    )
    .unwrap();

    let out = m.cmd().args(["setup", "--write"]).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let first_claude = std::fs::read_to_string(&claude).unwrap();
    let first_codex = std::fs::read_to_string(&codex).unwrap();

    let settings = read(&claude);
    assert_eq!(settings["model"], "opus");
    assert_eq!(settings["permissions"], json!({ "allow": ["Bash(ls)"] }));
    assert_eq!(settings["hooks"]["PreToolUse"][0]["hooks"][0], other);
    for event in CLAUDE_EVENTS {
        assert_eq!(ours(&settings, event, "claude-code"), 1, "{event}");
    }
    let hooks = read(&codex);
    for event in CODEX_EVENTS {
        assert_eq!(ours(&hooks, event, "codex"), 1, "{event}");
    }

    let again = m.cmd().args(["setup", "--write"]).output().unwrap();
    assert!(again.status.success());
    assert_eq!(std::fs::read_to_string(&claude).unwrap(), first_claude);
    assert_eq!(std::fs::read_to_string(&codex).unwrap(), first_codex);
}

#[test]
fn setup_write_leaves_managed_and_unreadable_settings_alone() {
    let m = Machine::new();
    let claude = m.home().join(".claude/settings.json");
    std::fs::create_dir_all(claude.parent().unwrap()).unwrap();
    let managed = m.dir.path().join("store-settings.json");
    std::fs::write(&managed, "{}").unwrap();
    std::os::unix::fs::symlink(&managed, &claude).unwrap();
    let codex = m.home().join(".codex/hooks.json");
    std::fs::create_dir_all(codex.parent().unwrap()).unwrap();
    std::fs::write(&codex, "{ not json").unwrap();

    let out = m.cmd().args(["setup", "--write"]).output().unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success());
    assert_eq!(std::fs::read_to_string(&managed).unwrap(), "{}");
    assert!(
        std::fs::symlink_metadata(&claude)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(std::fs::read_to_string(&codex).unwrap(), "{ not json");
    assert!(text.contains("link"), "{text}");
    assert!(text.contains("hooks.json"), "{text}");
}

/// The timeout of the companion's entry for `event`.
fn timeout(settings: &Value, event: &str) -> Value {
    settings["hooks"][event][0]["hooks"][0]["timeout"].clone()
}

#[test]
fn a_permission_prompts_hook_may_wait_a_day_for_the_person() {
    let m = Machine::new();
    let claude = m.home().join(".claude/settings.json");
    std::fs::create_dir_all(claude.parent().unwrap()).unwrap();
    // What an older companion wrote: every hook five seconds.
    let old = json!({ "hooks": { "PermissionRequest": [{ "hooks": [
        { "type": "command", "command": "fearlezz-companion hook claude-code", "timeout": 5 }
    ] }] } });
    std::fs::write(&claude, old.to_string()).unwrap();

    let out = m.cmd().args(["setup", "--write"]).output().unwrap();
    assert!(out.status.success());
    let settings = read(&claude);
    assert_eq!(
        timeout(&settings, "PermissionRequest"),
        json!(86400),
        "the older entry is given the day it may wait"
    );
    assert_eq!(
        ours(&settings, "PermissionRequest", "claude-code"),
        1,
        "still one entry"
    );
    assert_eq!(
        timeout(&settings, "Stop"),
        json!(5),
        "every other hook takes milliseconds"
    );
    let codex = read(&m.home().join(".codex/hooks.json"));
    assert_eq!(timeout(&codex, "PermissionRequest"), json!(86400));
}
