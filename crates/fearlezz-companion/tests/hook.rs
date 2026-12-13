//! `fearlezz-companion hook <agent>`: an agent tool's hook payload becomes a signal in the
//! local journal, and nothing private ever does.

mod common;

use std::path::Path;

use common::{Machine, assert_quiet};
use serde_json::{Value, json};

const SESSION: &str = "5f1c2d4e-session";

fn event(name: &str, cwd: &Path, extra: Value) -> Value {
    let mut payload = json!({
        "session_id": SESSION,
        "transcript_path": "/home/someone/.claude/projects/secret-transcript.jsonl",
        "cwd": cwd,
        "hook_event_name": name,
    });
    if let Value::Object(extra) = extra {
        for (k, v) in extra {
            payload[k] = v;
        }
    }
    payload
}

/// The kind of each journal line, with its `why` when it asked.
fn kinds(journal: &[Value]) -> Vec<String> {
    journal
        .iter()
        .map(|s| match s["why"].as_str() {
            Some(why) => format!("{}:{why}", s["kind"].as_str().unwrap()),
            None => s["kind"].as_str().unwrap().to_owned(),
        })
        .collect()
}

#[test]
fn claude_code_hooks_become_the_moments_of_a_session() {
    let m = Machine::new();
    let repo = m.repo("git@github.com:acme/widgets.git");
    let claude = |name: &str, extra: Value| m.hook("claude-code", &event(name, &repo, extra));

    claude("SessionStart", json!({ "source": "startup" }));
    claude("UserPromptSubmit", json!({ "prompt": "fix the login" }));
    claude(
        "PreToolUse",
        json!({ "tool_name": "Bash", "tool_input": { "command": "ls" } }),
    );
    // A heartbeat at most once a minute while nothing else happened.
    claude(
        "PostToolUse",
        json!({ "tool_name": "Bash", "tool_input": {}, "tool_response": {} }),
    );
    claude(
        "PreToolUse",
        json!({ "tool_name": "Edit", "tool_input": {} }),
    );
    claude(
        "PermissionRequest",
        json!({ "tool_name": "Bash", "tool_input": {} }),
    );
    // The same ask again, by notification, says nothing new.
    claude(
        "Notification",
        json!({ "notification_type": "permission_prompt", "message": "Claude needs your permission to use Bash" }),
    );
    // Working again after an ask is news, however soon.
    claude(
        "PostToolUse",
        json!({ "tool_name": "Bash", "tool_input": {}, "tool_response": {} }),
    );
    claude(
        "PreToolUse",
        json!({ "tool_name": "AskUserQuestion", "tool_input": {} }),
    );
    claude(
        "PostToolUseFailure",
        json!({ "tool_name": "Bash", "tool_input": {}, "error": "x" }),
    );
    claude("Stop", json!({ "stop_hook_active": false }));
    // Idle after a turn ended says nothing the stop did not.
    claude(
        "Notification",
        json!({ "notification_type": "idle_prompt", "message": "Claude is waiting for your input" }),
    );
    claude("SessionEnd", json!({ "reason": "prompt_input_exit" }));

    let journal = m.journal();
    assert_eq!(
        kinds(&journal),
        [
            "started",
            "prompted",
            "working",
            "asked:permission",
            "working",
            "asked:input",
            "working",
            "stopped",
            "ended"
        ]
    );
    let ns: Vec<u64> = journal.iter().map(|s| s["n"].as_u64().unwrap()).collect();
    assert_eq!(ns, (1..=9).collect::<Vec<u64>>());
    for s in &journal {
        assert_eq!(
            s["session"],
            json!({ "agent": "claude_code", "id": SESSION })
        );
        assert_eq!(
            s["place"],
            json!({ "repository": "acme/widgets", "branch": "feat/x", "folder": "widgets-worktree" })
        );
        assert!(s["at"].as_i64().unwrap() > 1_700_000_000_000);
        assert!(s.get("parent").is_none());
    }
}

#[test]
fn a_claude_code_subagent_is_a_session_of_its_own_with_its_parent() {
    let m = Machine::new();
    let repo = m.repo("https://github.com/acme/widgets.git");
    let sub = json!({ "agent_id": "agent-7", "agent_type": "Explore" });
    m.hook("claude-code", &event("SubagentStart", &repo, sub.clone()));
    let mut tool = sub.clone();
    tool["tool_name"] = json!("Read");
    m.hook("claude-code", &event("PreToolUse", &repo, tool));
    m.hook("claude-code", &event("SubagentStop", &repo, sub));

    let journal = m.journal();
    assert_eq!(kinds(&journal), ["started", "working", "ended"]);
    for s in &journal {
        assert_eq!(
            s["session"],
            json!({ "agent": "claude_code", "id": "agent-7" })
        );
    }
    assert_eq!(
        journal[0]["parent"],
        json!({ "agent": "claude_code", "id": SESSION })
    );
    assert_eq!(journal[0]["n"], 1);
}

#[test]
fn codex_hooks_become_the_moments_of_a_session() {
    let m = Machine::new();
    let repo = m.repo("ssh://git@github.com/acme/widgets");
    let codex = |name: &str, extra: Value| m.hook("codex", &event(name, &repo, extra));

    codex(
        "SessionStart",
        json!({ "source": "startup", "model": "gpt" }),
    );
    codex(
        "UserPromptSubmit",
        json!({ "turn_id": "t1", "prompt": "hi" }),
    );
    codex(
        "PreToolUse",
        json!({ "turn_id": "t1", "tool_name": "shell", "tool_input": {} }),
    );
    codex(
        "PermissionRequest",
        json!({ "turn_id": "t1", "tool_name": "shell", "tool_input": {} }),
    );
    codex(
        "PostToolUse",
        json!({ "turn_id": "t1", "tool_name": "shell", "tool_input": {} }),
    );
    codex(
        "Stop",
        json!({ "turn_id": "t1", "stop_hook_active": false }),
    );
    codex(
        "UserPromptSubmit",
        json!({ "turn_id": "t2", "prompt": "again" }),
    );
    codex("Interrupt", json!({ "turn_id": "t2" }));
    codex(
        "SubagentStart",
        json!({ "turn_id": "t2", "agent_id": "thread-9", "agent_type": "worker" }),
    );
    codex(
        "SubagentStop",
        json!({ "turn_id": "t2", "agent_id": "thread-9", "last_assistant_message": "done" }),
    );
    codex("SessionEnd", json!({ "reason": "other" }));

    let journal = m.journal();
    let own: Vec<&Value> = journal
        .iter()
        .filter(|s| s["session"]["id"] == SESSION)
        .collect();
    let own: Vec<Value> = own.into_iter().cloned().collect();
    assert_eq!(
        kinds(&own),
        [
            "started",
            "prompted",
            "working",
            "asked:permission",
            "working",
            "stopped",
            "prompted",
            "stopped",
            "ended"
        ]
    );
    assert!(own.iter().all(|s| s["session"]["agent"] == "codex"));
    assert_eq!(own[0]["place"]["repository"], "acme/widgets");
    let child: Vec<&Value> = journal
        .iter()
        .filter(|s| s["session"]["id"] == "thread-9")
        .collect();
    assert_eq!(child.len(), 2);
    assert_eq!(child[0]["kind"], "started");
    assert_eq!(child[1]["kind"], "ended");
    assert_eq!(
        child[0]["parent"],
        json!({ "agent": "codex", "id": SESSION })
    );
}

/// Only what the track model's allow list names leaves the machine: a permission prompt's
/// command and the agent's last message of a turn may; a prompt, a tool's input or answer, the
/// transcript, a path or a credential never.
#[test]
fn no_prompt_tool_input_path_or_credential_reaches_the_journal() {
    let m = Machine::new();
    let repo = m.repo("https://x-access-token:ghs_TOPSECRET@github.com/acme/widgets.git");
    let secrets = [
        "PROMPT_TEXT_SECRET",
        "TOOL_INPUT_SECRET",
        "TOOL_RESPONSE_SECRET",
        "secret-transcript",
        "ghs_TOPSECRET",
        "x-access-token",
    ];
    let c = |name: &str, extra: Value| m.hook("claude-code", &event(name, &repo, extra));
    c(
        "SessionStart",
        json!({ "source": "startup", "session_title": "a title" }),
    );
    c(
        "UserPromptSubmit",
        json!({ "prompt": "PROMPT_TEXT_SECRET in /etc/passwd" }),
    );
    c(
        "PreToolUse",
        json!({ "tool_name": "Bash", "tool_input": { "command": "cat TOOL_INPUT_SECRET" } }),
    );
    c(
        "PermissionRequest",
        json!({ "tool_name": "Bash", "tool_input": { "command": "make it" }, "transcript_path": "/tmp/secret-transcript.jsonl" }),
    );
    c(
        "PostToolUse",
        json!({ "tool_name": "Bash", "tool_input": {}, "tool_response": "TOOL_RESPONSE_SECRET" }),
    );
    c(
        "Stop",
        json!({ "last_assistant_message": "the last word", "transcript_path": "/tmp/secret-transcript.jsonl" }),
    );

    let text = m.journal_text();
    assert_eq!(m.journal().len(), 6);
    assert_eq!(
        m.journal()[3]["ask"]["words"],
        "Bash: make it",
        "a permission prompt's command is what it shows the person"
    );
    assert_eq!(
        m.journal()[5]["last_message"],
        "the last word",
        "the turn's last message is its last word"
    );
    for secret in secrets {
        assert!(!text.contains(secret), "{secret} leaked: {text}");
    }
    let path = repo.to_string_lossy();
    assert!(!text.contains(path.as_ref()), "the path leaked: {text}");
    assert!(!text.contains(m.dir.path().to_string_lossy().as_ref()));
    assert_eq!(m.journal()[0]["place"]["repository"], "acme/widgets");

    let shown = m.cmd().arg("show").output().unwrap();
    let shown = String::from_utf8(shown.stdout).unwrap();
    for secret in secrets {
        assert!(!shown.contains(secret), "{secret} shown: {shown}");
    }
}

#[test]
fn a_remote_off_github_names_no_repository() {
    let m = Machine::new();
    let repo = m.repo("git@gitlab.com:acme/widgets.git");
    m.hook("claude-code", &event("SessionStart", &repo, json!({})));
    let journal = m.journal();
    assert_eq!(
        journal[0]["place"],
        json!({ "branch": "feat/x", "folder": "widgets-worktree" })
    );
}

#[test]
fn a_folder_outside_git_is_named_by_its_folder_alone() {
    let m = Machine::new();
    let dir = m.dir.path().join("plain-folder");
    std::fs::create_dir_all(&dir).unwrap();
    m.hook("codex", &event("SessionStart", &dir, json!({})));
    assert_eq!(m.journal()[0]["place"], json!({ "folder": "plain-folder" }));
}

/// A hook reads its payload to the end whatever it makes of it, so the agent tool's write of a
/// payload larger than a pipe holds never breaks on a hook that already exited.
#[test]
fn every_hook_reads_its_whole_payload() {
    let m = Machine::new();
    let repo = m.repo("git@github.com:acme/widgets.git");
    let large = event(
        "SessionStart",
        &repo,
        json!({ "tool_input": "x".repeat(4 * 1024 * 1024) }),
    )
    .to_string();
    for agent in ["an-agent-nobody-knows", "claude-code"] {
        assert_quiet(&m.hook_raw(agent, large.as_bytes()));
    }
    // Past the most a hook reads, the rest is drained.
    let not_json = vec![b'x'; 17 * 1024 * 1024];
    assert_quiet(&m.hook_raw("claude-code", &not_json));
}

#[test]
fn bad_input_says_nothing_and_exits_zero() {
    let m = Machine::new();
    let repo = m.repo("git@github.com:acme/widgets.git");
    for payload in [
        &b""[..],
        b"not json",
        b"[1, 2]",
        b"{\"hook_event_name\": \"SessionStart\"}",
        b"{\"session_id\": \"s\"}",
        b"{\"session_id\": \"s\", \"hook_event_name\": \"SomethingNew\"}",
        b"{\"session_id\": \"s\", \"hook_event_name\": \"SubagentStart\"}",
        b"\xff\xfe\x00garbage",
    ] {
        assert_quiet(&m.hook_raw("claude-code", payload));
    }
    let good = event("SessionStart", &repo, json!({})).to_string();
    assert_quiet(&m.hook_raw("an-agent-nobody-knows", good.as_bytes()));
    assert_eq!(m.journal(), Vec::<Value>::new());

    // No git: the signal goes without its repository and branch.
    let out = m.hook_with("claude-code", good.as_bytes(), |c| {
        c.env("PATH", "/nonexistent");
    });
    assert_quiet(&out);
    assert_eq!(
        m.journal()[0]["place"],
        json!({ "folder": "widgets-worktree" })
    );

    // A state folder that cannot be written: nothing kept, still nothing said.
    let blocked = m.dir.path().join("blocked");
    std::fs::write(&blocked, "a file, not a folder").unwrap();
    let out = m.hook_with("claude-code", good.as_bytes(), |c| {
        c.env("XDG_STATE_HOME", &blocked);
    });
    assert_quiet(&out);

    // No home at all.
    let out = m.hook_with("codex", good.as_bytes(), |c| {
        c.env_remove("HOME")
            .env_remove("XDG_STATE_HOME")
            .env_remove("XDG_CONFIG_HOME");
    });
    assert_quiet(&out);
}

#[test]
fn parallel_hooks_never_share_an_n() {
    let m = Machine::new();
    let repo = m.repo("git@github.com:acme/widgets.git");
    let payload = event("UserPromptSubmit", &repo, json!({ "prompt": "go" })).to_string();
    std::thread::scope(|scope| {
        for _ in 0..24 {
            scope.spawn(|| assert_quiet(&m.hook_raw("claude-code", payload.as_bytes())));
        }
    });
    let mut ns: Vec<u64> = m
        .journal()
        .iter()
        .map(|s| s["n"].as_u64().unwrap())
        .collect();
    ns.sort_unstable();
    assert_eq!(ns, (1..=24).collect::<Vec<u64>>());
}

#[test]
fn sessions_count_apart() {
    let m = Machine::new();
    let repo = m.repo("git@github.com:acme/widgets.git");
    let mut other = event("SessionStart", &repo, json!({}));
    other["session_id"] = json!("other/../../session");
    m.hook("claude-code", &event("SessionStart", &repo, json!({})));
    m.hook("claude-code", &other);
    m.hook("codex", &event("SessionStart", &repo, json!({})));
    let ns: Vec<u64> = m
        .journal()
        .iter()
        .map(|s| s["n"].as_u64().unwrap())
        .collect();
    assert_eq!(ns, [1, 1, 1]);
    assert_eq!(m.journal()[1]["session"]["id"], "other/../../session");
}

#[test]
fn the_home_folder_is_never_named() {
    let m = Machine::new();
    m.hook("claude-code", &event("SessionStart", &m.home(), json!({})));
    let journal = m.journal();
    assert!(journal[0].get("place").is_none(), "{}", journal[0]);
}

#[test]
fn a_count_that_cannot_be_read_never_starts_again_at_one() {
    let m = Machine::new();
    let repo = m.repo("git@github.com:acme/widgets.git");
    m.hook("claude-code", &event("SessionStart", &repo, json!({})));
    m.hook("claude-code", &event("UserPromptSubmit", &repo, json!({})));
    let count = m.state().join(format!("sessions/claude_code-{SESSION}"));
    assert!(count.exists());
    std::fs::write(&count, "").unwrap();
    m.hook("claude-code", &event("Stop", &repo, json!({})));
    let ns: Vec<u64> = m
        .journal()
        .iter()
        .map(|s| s["n"].as_u64().unwrap())
        .collect();
    assert_eq!(ns, [1, 2, 3]);
}

#[test]
fn a_line_cut_short_never_swallows_the_next_signal() {
    let m = Machine::new();
    let repo = m.repo("git@github.com:acme/widgets.git");
    m.hook("claude-code", &event("SessionStart", &repo, json!({})));
    let journal = m.state().join("journal.jsonl");
    let mut text = std::fs::read_to_string(&journal).unwrap();
    text.push_str("{\"session\":{\"agent\":\"cla");
    std::fs::write(&journal, text).unwrap();
    m.hook("claude-code", &event("UserPromptSubmit", &repo, json!({})));
    let text = std::fs::read_to_string(&journal).unwrap();
    let signals: Vec<Value> = text
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    assert_eq!(signals.len(), 2);
    assert_eq!(signals[1]["kind"], "prompted");
    assert_eq!(signals[1]["n"], 2);
}
