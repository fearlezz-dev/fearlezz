//! Agent hooks: `fearlezz setup sync` writes them into each agent's own settings, and
//! `fearlezz setup hook <agent> <event>` answers them, so an agent finds out it skipped the
//! proof while it works: at the start of a session, after running a check's command by hand,
//! before opening or merging a pull request, and when it wants to stop.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::{Repo, executable};

/// `tests` passes; `unit` and each step of `validate` start with a command an agent would run
/// by hand, and pass here without a Cargo project or terraform.
const CONFIG: &str = r#"
[check.tests]
run = "true"
stage = "working"

[check.unit]
run = "cargo test --quiet || true"
stage = "working"

[check.validate]
run = ["terraform init -backend=false || true", "terraform validate -json || true"]
stage = "working"

[settings.skill]
agents = []
"#;

fn repo(config: &str) -> Repo {
    Repo::with_skill(config, &[("src/lib.rs", "fn a() {}\n")])
}

/// A branch whose code changed, with nothing proven yet.
fn changed() -> Repo {
    let repo = repo(&format!(
        "{CONFIG}\n[settings.hooks]\nagents = [\"claude\"]\n"
    ));
    repo.branch("feat/x");
    repo.fz(&["setup", "sync"]);
    repo.write("src/lib.rs", "fn b() {}\n");
    repo.commit("change");
    repo
}

fn shell(command: &str) -> String {
    serde_json::json!({
        "hook_event_name": "PreToolUse",
        "tool_name": "Bash",
        "tool_input": { "command": command },
    })
    .to_string()
}

fn hook(repo: &Repo, agent: &str, event: &str, input: &str) -> serde_json::Value {
    let out = repo.fz_input(&["setup", "hook", agent, event], input);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    if out.stdout.trim().is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout))
    }
}

fn denied(answer: &serde_json::Value) -> bool {
    answer["hookSpecificOutput"]["permissionDecision"] == "deny"
}

fn reason(answer: &serde_json::Value) -> String {
    answer["hookSpecificOutput"]["permissionDecisionReason"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

// Writing the hooks

#[test]
fn sync_writes_claude_code_hooks_by_default() {
    let repo = repo(CONFIG);
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    let text = std::fs::read_to_string(repo.path(".claude/settings.json")).unwrap();
    for part in [
        "\"SessionStart\"",
        "\"PreToolUse\"",
        "\"PostToolUse\"",
        "\"Stop\"",
        "fearlezz setup hook claude before-shell || true",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert!(!repo.path(".codex/hooks.json").exists());
    assert!(!repo.path(".cursor/hooks.json").exists());
}

#[test]
fn sync_writes_hooks_for_the_agents_the_project_uses() {
    let repo = repo(CONFIG);
    std::fs::create_dir_all(repo.path(".codex")).unwrap();
    std::fs::create_dir_all(repo.path(".cursor")).unwrap();
    repo.fz(&["setup", "sync"]);
    let codex = std::fs::read_to_string(repo.path(".codex/hooks.json")).unwrap();
    assert!(
        codex.contains("fearlezz setup hook codex stop || true"),
        "{codex}"
    );
    assert!(codex.contains("\"matcher\": \"Bash\""), "{codex}");
    let cursor = std::fs::read_to_string(repo.path(".cursor/hooks.json")).unwrap();
    assert!(cursor.contains("\"version\": 1"), "{cursor}");
    assert!(cursor.contains("\"beforeShellExecution\""), "{cursor}");
    assert!(
        cursor.contains("fearlezz setup hook cursor stop || true"),
        "{cursor}"
    );
}

/// A folder holding a `fearlezz` that is a shell script running `body`.
fn fake_fearlezz(body: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fearlezz");
    executable(&path, format!("#!/bin/sh\n{body}\n"));
    dir
}

#[test]
fn a_session_start_hook_that_fails_tells_the_agent_in_its_own_format() {
    let repo = repo(CONFIG);
    std::fs::create_dir_all(repo.path(".codex")).unwrap();
    std::fs::create_dir_all(repo.path(".cursor")).unwrap();
    assert!(repo.fz(&["setup", "sync"]).ok);
    let read = |path: &str| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(repo.path(path)).unwrap()).unwrap()
    };
    let claude = read(".claude/settings.json");
    let codex = read(".codex/hooks.json");
    let cursor = read(".cursor/hooks.json");
    // An older Fearlezz first on PATH has no `setup hook` and fails as clap does.
    let old = fake_fearlezz("echo \"error: unrecognized subcommand 'hook'\" >&2; exit 2");
    let path = format!("{}:/usr/bin:/bin", old.path().display());
    for (agent, settings, at, context) in [
        (
            "claude",
            &claude,
            "/hooks/SessionStart/0/hooks/0/command",
            "/hookSpecificOutput/additionalContext",
        ),
        (
            "codex",
            &codex,
            "/hooks/SessionStart/0/hooks/0/command",
            "/hookSpecificOutput/additionalContext",
        ),
        (
            "cursor",
            &cursor,
            "/hooks/sessionStart/0/command",
            "/additional_context",
        ),
    ] {
        let command = settings.pointer(at).and_then(|c| c.as_str()).unwrap();
        let out = std::process::Command::new("/bin/sh")
            .args(["-c", command])
            .env("PATH", &path)
            .current_dir(&repo.root)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert!(out.status.success(), "{agent}: {command}");
        let stdout = String::from_utf8(out.stdout).unwrap();
        let answer: serde_json::Value =
            serde_json::from_str(&stdout).unwrap_or_else(|e| panic!("{agent}: {e}: {stdout}"));
        let said = answer
            .pointer(context)
            .and_then(|c| c.as_str())
            .unwrap_or_default();
        assert!(
            said.contains("fearlezz setup hook failed"),
            "{agent}: {answer}"
        );
        assert!(said.contains("which -a fearlezz"), "{agent}: {answer}");
        assert!(said.contains("fearlezz --version"), "{agent}: {answer}");
    }
    // Other events stay quiet when the hook fails.
    let stop = claude
        .pointer("/hooks/Stop/0/hooks/0/command")
        .and_then(|c| c.as_str())
        .unwrap();
    assert!(stop.ends_with("|| true"), "{stop}");
}

#[test]
fn sync_names_an_older_fearlezz_on_path() {
    let repo = repo(CONFIG);
    let old = fake_fearlezz("echo 'fearlezz 0.1.0'");
    let newer = fake_fearlezz("echo 'fearlezz 999.0.0'");
    let broken = fake_fearlezz("exit 1");
    // git, which Fearlezz runs, from a folder of its own, so no other fearlezz is on PATH.
    let git = tempfile::tempdir().unwrap();
    let real = String::from_utf8(
        std::process::Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    std::os::unix::fs::symlink(real.trim(), git.path().join("git")).unwrap();
    let path = |dirs: &[&std::path::Path]| {
        let mut all: Vec<String> = dirs.iter().map(|d| d.display().to_string()).collect();
        all.extend(["/usr/bin".into(), "/bin".into()]);
        all.join(":")
    };
    let both = path(&[old.path(), newer.path(), broken.path(), git.path()]);
    let out = repo.fz_env(&["setup", "sync"], &[("PATH", &both)]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let line = format!(
        "older fearlezz on PATH: {} is 0.1.0 while this one is {}; agents and hooks that run fearlezz \
         from PATH run the first one there",
        old.path().join("fearlezz").display(),
        env!("CARGO_PKG_VERSION")
    );
    assert!(out.stdout.contains(&line), "{}", out.stdout);
    assert!(!out.stdout.contains("999.0.0"), "{}", out.stdout);
    assert_eq!(
        out.stdout.matches("older fearlezz").count(),
        1,
        "{}",
        out.stdout
    );
    assert!(out.last_line().starts_with("next:"), "{}", out.stdout);

    // None, nothing said.
    let out = repo.fz_env(&["setup", "sync"], &[("PATH", &path(&[git.path()]))]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(!out.stdout.contains("older fearlezz"), "{}", out.stdout);
}

#[test]
fn the_project_names_which_agents_get_hooks() {
    let repo = repo(&format!(
        "{CONFIG}\n[settings.hooks]\nagents = [\"cursor\"]\n"
    ));
    repo.fz(&["setup", "sync"]);
    assert!(repo.path(".cursor/hooks.json").exists());
    let claude = std::fs::read_to_string(repo.path(".claude/settings.json")).unwrap_or_default();
    assert!(!claude.contains("setup hook"), "{claude}");
}

#[test]
fn an_unknown_agent_is_an_error_naming_the_agents() {
    let repo = repo(&format!(
        "{CONFIG}\n[settings.hooks]\nagents = [\"cluade\"]\n"
    ));
    let out = repo.fz(&["setup", "sync"]);
    assert!(!out.ok);
    assert!(
        out.stderr.contains("claude, codex, cursor"),
        "{}",
        out.stderr
    );
}

#[test]
fn removed_hooks_are_drift_the_settings_check_finds() {
    let repo = repo(&format!(
        "{CONFIG}\n[settings.hooks]\nagents = [\"claude\"]\n"
    ));
    repo.fz(&["setup", "sync"]);
    repo.commit("hooks");
    repo.write(".claude/settings.json", "{}\n");
    let out = repo.fz(&["run", "settings"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains(".claude/settings.json"),
        "{}",
        out.stdout
    );
}

/// A project that gives `agent` its proof hooks and has `existing` as its hooks file.
fn with_hooks_file(agent: &str, path: &str, existing: &serde_json::Value) -> Repo {
    let repo = repo(&format!(
        "{CONFIG}\n[settings.hooks]\nagents = [\"{agent}\"]\n"
    ));
    repo.write(path, &format!("{existing:#}\n"));
    repo
}

/// The JSON file `path` after a sync, which a second sync must leave byte for byte alone and
/// the settings check must take. The home folder is a temporary one too.
fn synced(repo: &Repo, path: &str) -> serde_json::Value {
    let home = [("HOME", repo.cache.to_str().unwrap())];
    let sync = || {
        let out = repo.fz_env(&["setup", "sync"], &home);
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        std::fs::read_to_string(repo.path(path)).unwrap()
    };
    let text = sync();
    assert_eq!(text, sync(), "a second sync changes nothing");
    let check = repo.fz_env(&["run", "settings"], &home);
    assert!(check.ok, "{}\n{}", check.stdout, check.stderr);
    serde_json::from_str(&text).unwrap()
}

/// What a fresh project gets for `event`, one entry of its list.
fn own_entry(agent: &str, path: &str, event: &str) -> serde_json::Value {
    let fresh = with_hooks_file(agent, path, &serde_json::json!({}));
    let written = synced(&fresh, path);
    let entries = written["hooks"][event].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{written}");
    entries[0].clone()
}

/// A hook of the project's own, in the shape Claude Code and Codex read.
fn project_hook(matcher: &str, name: &str) -> serde_json::Value {
    serde_json::json!({
        "matcher": matcher,
        "hooks": [{ "type": "command", "command": format!("true {name}"), "timeout": 5 }],
    })
}

const CLAUDE: &str = ".claude/settings.json";

#[test]
fn a_projects_own_hooks_on_the_same_events_stay_in_their_order() {
    for (agent, path) in [("claude", CLAUDE), ("codex", ".codex/hooks.json")] {
        for event in ["SessionStart", "PreToolUse", "PostToolUse", "Stop"] {
            let first = project_hook("Bash", "first");
            let second = project_hook("Edit", "second");
            let repo = with_hooks_file(
                agent,
                path,
                &serde_json::json!({ "hooks": {
                    event: [first, second],
                    "Notification": [project_hook("", "other")],
                }}),
            );
            let written = synced(&repo, path);
            assert_eq!(
                written["hooks"][event],
                serde_json::json!([first, second, own_entry(agent, path, event)]),
                "{agent} {event}"
            );
            assert_eq!(
                written["hooks"]["Notification"],
                serde_json::json!([project_hook("", "other")]),
                "{agent}"
            );
        }
    }
}

#[test]
fn a_projects_own_cursor_hooks_on_the_same_events_stay_in_their_order() {
    let path = ".cursor/hooks.json";
    for event in ["sessionStart", "beforeShellExecution", "stop"] {
        let first = serde_json::json!({ "command": "true first", "timeout": 5 });
        let second = serde_json::json!({ "command": "true second" });
        let repo = with_hooks_file(
            "cursor",
            path,
            &serde_json::json!({ "version": 1, "hooks": { event: [first, second] } }),
        );
        assert_eq!(
            synced(&repo, path)["hooks"][event],
            serde_json::json!([first, second, own_entry("cursor", path, event)]),
            "{event}"
        );
    }
}

#[test]
fn a_projects_hooks_around_fearlezzs_keep_their_places() {
    let own = own_entry("claude", CLAUDE, "Stop");
    let before = project_hook("", "before");
    let after = project_hook("", "after");
    let repo = with_hooks_file(
        "claude",
        CLAUDE,
        &serde_json::json!({ "hooks": { "Stop": [before, own, after] } }),
    );
    assert_eq!(
        synced(&repo, CLAUDE)["hooks"]["Stop"],
        serde_json::json!([before, own, after])
    );
}

/// A person may add their hook to the group Fearlezz wrote, beside its own.
#[test]
fn a_projects_hook_in_fearlezzs_own_group_stays_there() {
    let own = own_entry("claude", CLAUDE, "PreToolUse");
    let theirs = serde_json::json!({ "type": "command", "command": "true theirs" });
    let mut shared = own.clone();
    shared["hooks"] = serde_json::json!([theirs, own["hooks"][0]]);
    let repo = with_hooks_file(
        "claude",
        CLAUDE,
        &serde_json::json!({ "hooks": { "PreToolUse": [shared] } }),
    );
    assert_eq!(
        synced(&repo, CLAUDE)["hooks"]["PreToolUse"],
        serde_json::json!([shared])
    );
}

/// Moved to a matcher that never sees a shell command, Fearlezz's hook would do nothing.
#[test]
fn fearlezzs_hook_leaves_a_group_that_would_not_run_it() {
    let own = own_entry("claude", CLAUDE, "PreToolUse");
    let theirs = project_hook("Edit", "theirs");
    let mut shared = theirs.clone();
    shared["hooks"] = serde_json::json!([own["hooks"][0], theirs["hooks"][0]]);
    let repo = with_hooks_file(
        "claude",
        CLAUDE,
        &serde_json::json!({ "hooks": { "PreToolUse": [shared] } }),
    );
    assert_eq!(
        synced(&repo, CLAUDE)["hooks"]["PreToolUse"],
        serde_json::json!([theirs, own])
    );
}

/// What an older Fearlezz wrote, what someone changed on it and a second copy all become the
/// one hook of this version, in the place of the first.
#[test]
fn older_changed_and_doubled_hooks_of_fearlezz_become_one() {
    let theirs = project_hook("", "theirs");
    let group = |command: &str| {
        serde_json::json!({
            "hooks": [{ "type": "command", "command": command, "timeout": 1 }],
        })
    };
    for (event, name) in [("SessionStart", "session-start"), ("Stop", "stop")] {
        let own = own_entry("claude", CLAUDE, event);
        let older = group(&format!("fearlezz setup hook claude {name} || true"));
        let repo = with_hooks_file(
            "claude",
            CLAUDE,
            &serde_json::json!({ "hooks": { event: [older, theirs, own, older] } }),
        );
        assert_eq!(
            synced(&repo, CLAUDE)["hooks"][event],
            serde_json::json!([own, theirs]),
            "{event}"
        );
    }
    let own = own_entry("claude", CLAUDE, "SessionStart");
    let reworded = group(
        "fearlezz setup hook claude session-start || printf '%s\\n' '{\"told\":\"older words\"}'",
    );
    let repo = with_hooks_file(
        "claude",
        CLAUDE,
        &serde_json::json!({ "hooks": { "SessionStart": [reworded, theirs] } }),
    );
    assert_eq!(
        synced(&repo, CLAUDE)["hooks"]["SessionStart"],
        serde_json::json!([own, theirs])
    );
}

#[test]
fn doubled_hooks_of_fearlezz_become_one_for_codex_and_cursor_too() {
    let cursor = serde_json::json!({ "command": "true theirs" });
    for (agent, path, event, theirs) in [
        (
            "codex",
            ".codex/hooks.json",
            "Stop",
            project_hook("", "theirs"),
        ),
        ("cursor", ".cursor/hooks.json", "stop", cursor),
    ] {
        let own = own_entry(agent, path, event);
        let command = format!("fearlezz setup hook {agent} stop");
        let bare = if agent == "cursor" {
            serde_json::json!({ "command": command })
        } else {
            serde_json::json!({ "hooks": [{ "type": "command", "command": command }] })
        };
        let repo = with_hooks_file(
            agent,
            path,
            &serde_json::json!({ "hooks": { event: [bare, theirs, own] } }),
        );
        assert_eq!(
            synced(&repo, path)["hooks"][event],
            serde_json::json!([own, theirs]),
            "{agent}"
        );
    }
}

#[test]
fn an_entry_fearlezz_does_not_know_stays_as_it_is() {
    let own = own_entry("claude", CLAUDE, "Stop");
    let prompt = serde_json::json!({ "hooks": [{ "type": "prompt", "prompt": "Done?" }] });
    let empty = serde_json::json!({ "hooks": [] });
    let repo = with_hooks_file(
        "claude",
        CLAUDE,
        &serde_json::json!({ "hooks": { "Stop": [prompt, empty] } }),
    );
    assert_eq!(
        synced(&repo, CLAUDE)["hooks"]["Stop"],
        serde_json::json!([prompt, empty, own])
    );
}

/// Fearlezz cannot tell whose a command is that only holds its own, so it takes it for the
/// project's.
#[test]
fn a_command_that_does_more_than_fearlezzs_hook_is_the_projects() {
    let own = own_entry("claude", CLAUDE, "Stop");
    let theirs: Vec<serde_json::Value> = [
        "fearlezz setup hook claude stop && true theirs",
        "fearlezz setup hook claude stop || true; true theirs",
        "true theirs; fearlezz setup hook claude stop || true",
        "fearlezz setup hook claude stop || printf '%s\\n' 'a'; true 'b'",
        "fearlezz setup hook codex stop || true",
    ]
    .iter()
    .map(|command| serde_json::json!({ "hooks": [{ "type": "command", "command": command }] }))
    .collect();
    let repo = with_hooks_file(
        "claude",
        CLAUDE,
        &serde_json::json!({ "hooks": { "Stop": theirs } }),
    );
    let mut all = theirs;
    all.push(own);
    assert_eq!(
        synced(&repo, CLAUDE)["hooks"]["Stop"],
        serde_json::json!(all)
    );
}

#[test]
fn a_projects_own_hook_never_hides_that_fearlezzs_is_missing_or_changed() {
    let theirs = project_hook("Bash", "theirs");
    let own = own_entry("claude", CLAUDE, "PreToolUse");
    let mut slowed = own.clone();
    slowed["hooks"][0]["timeout"] = serde_json::json!(1);
    let mut elsewhere = own.clone();
    elsewhere["matcher"] = serde_json::json!("Edit");
    for drifted in [
        serde_json::json!([theirs]),
        serde_json::json!([theirs, slowed]),
        serde_json::json!([theirs, elsewhere]),
        serde_json::json!([theirs, own, own]),
    ] {
        let repo = with_hooks_file("claude", CLAUDE, &serde_json::json!({}));
        let mut settings = synced(&repo, CLAUDE);
        repo.commit("hooks");
        settings["hooks"]["PreToolUse"] = drifted.clone();
        repo.write(CLAUDE, &format!("{settings:#}\n"));
        let home = [("HOME", repo.cache.to_str().unwrap())];
        let out = repo.fz_env(&["run", "settings"], &home);
        assert!(!out.ok, "{drifted}\n{}", out.stdout);
        assert!(out.stdout.contains(CLAUDE), "{}", out.stdout);
        assert_eq!(
            synced(&repo, CLAUDE)["hooks"]["PreToolUse"],
            serde_json::json!([theirs, own]),
            "{drifted}"
        );
    }
}

/// What the file holds in a shape no hook has may still be someone's, so Fearlezz leaves it, and
/// every other file, as it is and says where to look.
#[test]
fn a_hooks_file_of_the_wrong_shape_is_named_and_left_alone() {
    let object = serde_json::json!({ "command": "true theirs" });
    let list = serde_json::json!([object]);
    let text = serde_json::json!("true theirs");
    let null = serde_json::Value::Null;
    let mut lost = Vec::new();
    for (agent, path, event) in [
        ("claude", CLAUDE, "Stop"),
        ("codex", ".codex/hooks.json", "Stop"),
        ("cursor", ".cursor/hooks.json", "stop"),
    ] {
        let mut cases = Vec::new();
        for (shape, is) in [(&list, "a list"), (&text, "text"), (&null, "null")] {
            cases.push((shape.clone(), format!("the file is {is}, not an object")));
            cases.push((
                serde_json::json!({ "hooks": shape }),
                format!("hooks is {is}, not an object"),
            ));
        }
        for (shape, is) in [(&object, "an object"), (&text, "text"), (&null, "null")] {
            cases.push((
                serde_json::json!({ "hooks": { event: shape } }),
                format!("hooks.{event} is {is}, not a list"),
            ));
        }
        for (existing, says) in cases {
            // Clippy's settings are a second file for the sync to write.
            let repo = repo(&format!(
                "{CONFIG}\n[settings.hooks]\nagents = [\"{agent}\"]\n\n\
                 [settings.clippy]\nmsrv = \"1.80\"\n"
            ));
            repo.write(path, &format!("{existing:#}\n"));
            let before = std::fs::read(repo.path(path)).unwrap();
            let home = [("HOME", repo.cache.to_str().unwrap())];
            let out = repo.fz_env(&["setup", "sync"], &home);
            if before != std::fs::read(repo.path(path)).unwrap() {
                lost.push(format!("{agent} {existing}"));
                continue;
            }
            assert!(!out.ok, "{agent} {existing}\n{}", out.stdout);
            assert!(
                out.stderr.contains(path) && out.stderr.contains(&says),
                "{agent} {existing}\n{}",
                out.stderr
            );
            assert!(
                !repo.path("clippy.toml").exists(),
                "{agent} {existing}: no other file is written"
            );
            let check = repo.fz_env(&["run", "settings"], &home);
            assert!(!check.ok, "{agent} {existing}\n{}", check.stdout);
            // A finding of the check's own, so the run goes on to the other checks.
            assert!(
                check.stdout.contains(&says) && !check.stderr.contains("error:"),
                "{agent} {existing}\n{}\n{}",
                check.stdout,
                check.stderr
            );
            repo.write(path, "{}\n");
            assert!(repo.fz_env(&["setup", "sync"], &home).ok);
            assert!(
                repo.path("clippy.toml").exists(),
                "corrected, all is written"
            );
        }
    }
    assert!(lost.is_empty(), "overwritten:\n{}", lost.join("\n"));
}

/// The config names the event's whole list, so it says what stands there instead.
#[test]
fn a_hook_list_the_config_names_replaces_one_of_the_wrong_shape() {
    let repo = repo(&format!(
        "{CONFIG}\n[settings.hooks]\nagents = [\"claude\"]\n\n\
         [[settings.claude.hooks.Stop]]\nhooks = [{{ type = \"command\", command = \"true config\" }}]\n"
    ));
    repo.write(CLAUDE, r#"{ "hooks": { "Stop": "true theirs" } }"#);
    assert_eq!(
        synced(&repo, CLAUDE)["hooks"]["Stop"],
        serde_json::json!([{ "hooks": [{ "type": "command", "command": "true config" }] }])
    );
}

/// A config that names the list of each of `events` itself, for `agents`.
fn naming(agents: &str, events: &[&str]) -> String {
    let lists: Vec<String> = events
        .iter()
        .map(|event| {
            format!(
                "[[settings.claude.hooks.{event}]]\n\
                 hooks = [{{ type = \"command\", command = \"true config\" }}]\n"
            )
        })
        .collect();
    format!(
        "{CONFIG}\n[settings.hooks]\nagents = {agents}\n\n{}",
        lists.concat()
    )
}

const CLAUDE_EVENTS: [&str; 4] = ["SessionStart", "PreToolUse", "PostToolUse", "Stop"];

/// Naming events allows replacing their lists, never what else the file holds.
#[test]
fn naming_every_event_does_not_allow_overwriting_the_whole_file() {
    let theirs = serde_json::json!([{ "command": "true theirs" }]);
    let mut lost = Vec::new();
    for config in [
        naming("[\"claude\"]", &CLAUDE_EVENTS),
        naming("[]", &["Stop"]),
        naming("[]", &["Notification"]),
    ] {
        for (existing, says) in [
            (theirs.clone(), "the file is a list, not an object"),
            (
                serde_json::json!("theirs"),
                "the file is text, not an object",
            ),
            (serde_json::Value::Null, "the file is null, not an object"),
            (
                serde_json::json!({ "model": "theirs", "hooks": theirs }),
                "hooks is a list, not an object",
            ),
            (
                serde_json::json!({ "hooks": "theirs" }),
                "hooks is text, not an object",
            ),
            (
                serde_json::json!({ "hooks": null }),
                "hooks is null, not an object",
            ),
        ] {
            let repo = repo(&config);
            repo.write(CLAUDE, &format!("{existing:#}\n"));
            let before = std::fs::read(repo.path(CLAUDE)).unwrap();
            let home = [("HOME", repo.cache.to_str().unwrap())];
            let out = repo.fz_env(&["setup", "sync"], &home);
            if before != std::fs::read(repo.path(CLAUDE)).unwrap() {
                lost.push(existing.to_string());
                continue;
            }
            assert!(!out.ok, "{existing}\n{}", out.stdout);
            assert!(
                out.stderr.contains(CLAUDE) && out.stderr.contains(says),
                "{existing}\n{}",
                out.stderr
            );
            let check = repo.fz_env(&["run", "settings"], &home);
            assert!(!check.ok && check.stdout.contains(says), "{}", check.stdout);
        }
    }
    assert!(lost.is_empty(), "overwritten:\n{}", lost.join("\n"));
}

/// `[settings.claude]` with `hooks` below it, for `agents`.
fn claude_config(agents: &str, hooks: &str) -> String {
    format!("{CONFIG}\n[settings.hooks]\nagents = {agents}\n\n[settings.claude]\n{hooks}\n")
}

/// A slip in the config, such as text for a table, may not cost the hooks in the file.
#[test]
fn hooks_of_the_wrong_shape_in_the_config_are_named_and_write_nothing() {
    let table = "[settings.claude] hooks must be a table";
    let mut lost = Vec::new();
    for agents in ["[\"claude\"]", "[]"] {
        for (hooks, says) in [
            ("hooks = \"text\"", table),
            ("hooks = [\"text\"]", table),
            ("hooks = false", table),
            (
                "hooks.Stop = \"text\"",
                "[settings.claude.hooks] Stop must be a list",
            ),
            (
                "hooks.Stop = { command = \"true config\" }",
                "[settings.claude.hooks] Stop must be a list",
            ),
            (
                "hooks.Notification = 1",
                "[settings.claude.hooks] Notification must be a list",
            ),
        ] {
            let repo = repo(&claude_config(agents, hooks));
            let theirs = serde_json::json!({ "hooks": {
                "Stop": [project_hook("", "theirs")],
                "Notification": [project_hook("", "other")],
            }});
            repo.write(CLAUDE, &format!("{theirs:#}\n"));
            let before = std::fs::read(repo.path(CLAUDE)).unwrap();
            let home = [("HOME", repo.cache.to_str().unwrap())];
            let out = repo.fz_env(&["setup", "sync"], &home);
            if before != std::fs::read(repo.path(CLAUDE)).unwrap() {
                lost.push(format!("agents = {agents}, {hooks}"));
                continue;
            }
            assert!(!out.ok, "{hooks}\n{}", out.stdout);
            assert!(
                out.stderr.contains("fearlezz.toml") && out.stderr.contains(says),
                "{hooks}\n{}",
                out.stderr
            );
            let check = repo.fz_env(&["run", "settings"], &home);
            assert!(
                !check.ok && check.stdout.contains(says) && !check.stderr.contains("error:"),
                "{hooks}\n{}\n{}",
                check.stdout,
                check.stderr
            );
        }
    }
    assert!(lost.is_empty(), "overwritten:\n{}", lost.join("\n"));
}

#[test]
fn no_hooks_or_an_empty_list_in_the_config_is_no_mistake() {
    let theirs = project_hook("", "theirs");
    let other = serde_json::json!([project_hook("", "other")]);
    let own = own_entry("claude", CLAUDE, "Stop");
    let joined = serde_json::json!([theirs, own]);
    for (agents, hooks, stop) in [
        ("[\"claude\"]", "model = \"config\"", &joined),
        ("[\"claude\"]", "hooks = {}", &joined),
        ("[\"claude\"]", "hooks.Stop = []", &serde_json::json!([])),
        ("[]", "hooks = {}", &serde_json::json!([theirs])),
        ("[]", "hooks.Stop = []", &serde_json::json!([])),
    ] {
        let repo = repo(&claude_config(agents, hooks));
        repo.write(
            CLAUDE,
            &serde_json::json!({ "hooks": { "Stop": [theirs], "Notification": other } })
                .to_string(),
        );
        let written = synced(&repo, CLAUDE);
        assert_eq!(&written["hooks"]["Stop"], stop, "{agents} {hooks}");
        assert_eq!(written["hooks"]["Notification"], other, "{agents} {hooks}");
    }
}

/// The base branch's config is read too, so a mistake there may not hold up its repair.
#[test]
fn a_change_may_repair_hooks_of_the_wrong_shape_in_the_config() {
    let repo = repo(&claude_config("[\"claude\"]", "hooks = \"text\""));
    repo.branch("fix/x");
    repo.write("fearlezz.toml", &claude_config("[\"claude\"]", ""));
    synced(&repo, CLAUDE);
    repo.commit("repair");
    let home = [("HOME", repo.cache.to_str().unwrap())];
    let out = repo.fz_env(&["run"], &home);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

#[test]
fn naming_every_event_replaces_their_lists_and_nothing_else() {
    let repo = repo(&naming("[\"claude\"]", &CLAUDE_EVENTS));
    let other = serde_json::json!([project_hook("", "other")]);
    let named = serde_json::json!([{ "hooks": [{ "type": "command", "command": "true config" }] }]);
    repo.write(
        CLAUDE,
        &serde_json::json!({
            "model": "theirs",
            "hooks": {
                "Notification": other,
                "SessionStart": [project_hook("", "file")],
                "PreToolUse": "text",
                "Stop": { "command": "true file" },
            },
        })
        .to_string(),
    );
    let written = synced(&repo, CLAUDE);
    assert_eq!(written["model"], "theirs");
    assert_eq!(written["hooks"]["Notification"], other);
    for event in CLAUDE_EVENTS {
        assert_eq!(written["hooks"][event], named, "{event}");
    }
}

#[test]
fn a_hooks_file_of_the_wrong_shape_does_not_end_the_run() {
    let repo = changed();
    repo.write(CLAUDE, "[]\n");
    let home = [("HOME", repo.cache.to_str().unwrap())];
    let out = repo.fz_env(&["run"], &home);
    assert!(!out.ok);
    assert!(
        out.stdout.contains("fail settings") && out.stdout.contains("4 checks: 3 passed, 1 failed"),
        "{}\n{}",
        out.stdout,
        out.stderr
    );
}

/// `[settings.claude.hooks]` names an event's whole list, as every list there does.
#[test]
fn a_hook_list_the_config_names_is_written_as_it_says() {
    let repo = repo(&format!(
        "{CONFIG}\n[settings.hooks]\nagents = [\"claude\"]\n\n\
         [[settings.claude.hooks.Stop]]\nhooks = [{{ type = \"command\", command = \"true config\" }}]\n"
    ));
    repo.write(
        CLAUDE,
        &serde_json::json!({ "hooks": { "Stop": [project_hook("", "file")] } }).to_string(),
    );
    assert_eq!(
        synced(&repo, CLAUDE)["hooks"]["Stop"],
        serde_json::json!([{ "hooks": [{ "type": "command", "command": "true config" }] }])
    );
}

// At the start of a session

#[test]
fn a_session_starts_with_where_the_work_stands() {
    let repo = changed();
    let answer = hook(&repo, "claude", "session-start", "{}");
    let context = answer["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert_eq!(
        answer["hookSpecificOutput"]["hookEventName"],
        "SessionStart"
    );
    assert!(context.contains("next:"), "{context}");
    assert!(context.contains("fearlezz run"), "{context}");
}

// Before a pull request is opened or merged

#[test]
fn a_push_passes_since_ci_proves_it() {
    let repo = changed();
    let answer = hook(
        &repo,
        "claude",
        "before-shell",
        &shell("git push -u origin feat/x"),
    );
    assert!(answer.is_null(), "{answer}");
}

#[test]
fn a_command_hidden_in_a_longer_line_is_seen() {
    let repo = changed();
    let answer = hook(
        &repo,
        "claude",
        "before-shell",
        &shell("cargo fmt && gh pr create --fill"),
    );
    assert!(denied(&answer), "{answer}");
}

#[test]
fn merging_past_ci_is_left_to_a_person() {
    let repo = changed();
    repo.fz(&["run", "--stage", "merge", "--reason", "done"]);
    for command in ["gh pr merge 2 --admin --squash", "gh pr merge --admin"] {
        let answer = hook(&repo, "claude", "before-shell", &shell(command));
        assert!(denied(&answer), "{command}: {answer}");
        assert!(reason(&answer).contains("person"), "{answer}");
    }
    let plain = hook(
        &repo,
        "claude",
        "before-shell",
        &shell("gh pr merge 2 --squash"),
    );
    assert!(plain.is_null(), "{plain}");
}

#[test]
fn a_pull_request_needs_ready_unless_it_is_a_draft() {
    let repo = changed();
    let answer = hook(
        &repo,
        "claude",
        "before-shell",
        &shell("gh pr create --fill"),
    );
    assert!(denied(&answer), "{answer}");
    assert!(reason(&answer).contains("--draft"), "{answer}");

    let draft = hook(
        &repo,
        "claude",
        "before-shell",
        &shell("gh pr create --draft --fill"),
    );
    assert!(draft.is_null(), "{draft}");

    repo.fz(&["run", "--stage", "merge", "--reason", "done"]);
    let ready = hook(
        &repo,
        "claude",
        "before-shell",
        &shell("gh pr create --fill"),
    );
    assert!(ready.is_null(), "{ready}");
}

#[test]
fn other_commands_pass() {
    let repo = changed();
    let answer = hook(&repo, "claude", "before-shell", &shell("git status"));
    assert!(answer.is_null(), "{answer}");
}

#[test]
fn nothing_to_prove_means_nothing_to_refuse() {
    let repo = repo(&format!(
        "{CONFIG}\n[settings.hooks]\nagents = [\"claude\"]\n"
    ));
    let answer = hook(
        &repo,
        "claude",
        "before-shell",
        &shell("gh pr create --fill"),
    );
    assert!(answer.is_null(), "{answer}");
}

// After a check's command run by hand

#[test]
fn a_checks_command_run_by_hand_is_not_proof() {
    let repo = changed();
    let input = serde_json::json!({
        "hook_event_name": "PostToolUse",
        "tool_name": "Bash",
        "tool_input": { "command": "cargo test --quiet -p app" },
    });
    let answer = hook(&repo, "claude", "after-shell", &input.to_string());
    assert_eq!(answer["hookSpecificOutput"]["hookEventName"], "PostToolUse");
    let context = answer["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(context.contains("not proof"), "{context}");
    assert!(context.contains("fearlezz run unit"), "{context}");
}

#[test]
fn the_last_step_of_a_check_run_by_hand_is_not_proof_and_a_step_before_it_is_no_attempt() {
    let repo = changed();
    let ran = |command: &str| {
        let input = serde_json::json!({
            "hook_event_name": "PostToolUse",
            "tool_name": "Bash",
            "tool_input": { "command": command },
        });
        hook(&repo, "claude", "after-shell", &input.to_string())
    };
    assert!(ran("terraform init -backend=false").is_null());
    let answer = ran("terraform validate");
    let context = answer["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(context.contains("fearlezz run validate"), "{context}");
}

// When the agent wants to stop

#[test]
fn stopping_with_unproven_work_is_blocked_once() {
    let repo = changed();
    let answer = hook(&repo, "claude", "stop", "{\"stop_hook_active\": false}");
    assert_eq!(answer["decision"], "block", "{answer}");
    assert!(
        answer["reason"].as_str().unwrap().contains("say ask"),
        "{answer}"
    );

    let again = hook(&repo, "claude", "stop", "{\"stop_hook_active\": true}");
    assert!(again.is_null(), "{again}");
}

#[test]
fn waiting_for_the_developer_lets_the_agent_stop() {
    let repo = changed();
    repo.fz(&["say", "ask", "which way?"]);
    let answer = hook(&repo, "claude", "stop", "{\"stop_hook_active\": false}");
    assert!(answer.is_null(), "{answer}");
}

#[test]
fn proven_work_lets_the_agent_stop() {
    let repo = changed();
    repo.fz(&["run", "--stage", "merge", "--reason", "done"]);
    let answer = hook(&repo, "claude", "stop", "{\"stop_hook_active\": false}");
    assert!(answer.is_null(), "{answer}");
}

// Other agents and other places

#[test]
fn codex_answers_as_claude_code_does() {
    let repo = changed();
    let answer = hook(
        &repo,
        "codex",
        "before-shell",
        &shell("gh pr create --fill"),
    );
    assert!(denied(&answer), "{answer}");
}

#[test]
fn cursor_gets_its_own_answers() {
    let repo = changed();
    let deny = hook(
        &repo,
        "cursor",
        "before-shell",
        &serde_json::json!({ "command": "gh pr create --fill" }).to_string(),
    );
    assert_eq!(deny["permission"], "deny", "{deny}");
    assert!(
        deny["agent_message"].as_str().unwrap().contains("--draft"),
        "{deny}"
    );

    let allow = hook(
        &repo,
        "cursor",
        "before-shell",
        &serde_json::json!({ "command": "ls" }).to_string(),
    );
    assert_eq!(allow["permission"], "allow", "{allow}");

    let stop = hook(
        &repo,
        "cursor",
        "stop",
        "{\"status\": \"completed\", \"loop_count\": 0}",
    );
    assert!(stop["followup_message"].as_str().is_some(), "{stop}");
    let again = hook(
        &repo,
        "cursor",
        "stop",
        "{\"status\": \"completed\", \"loop_count\": 1}",
    );
    assert!(again.get("followup_message").is_none(), "{again}");

    let start = hook(&repo, "cursor", "session-start", "{}");
    assert!(start["additional_context"].as_str().is_some(), "{start}");
}

#[test]
fn the_hook_reads_the_project_from_its_input() {
    let repo = changed();
    let input = serde_json::json!({
        "cwd": repo.root.to_str().unwrap(),
        "tool_input": { "command": "gh pr create --fill" },
    });
    let answer = hook(&repo, "claude", "before-shell", &input.to_string());
    assert!(denied(&answer), "{answer}");
}

#[test]
fn outside_a_repository_a_hook_stays_quiet() {
    let dir = tempfile::tempdir().unwrap();
    let out = assert_cmd::Command::cargo_bin("fearlezz")
        .unwrap()
        .args(["setup", "hook", "claude", "stop"])
        .current_dir(dir.path())
        .write_stdin("{\"stop_hook_active\": false}")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}
