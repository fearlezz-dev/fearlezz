//! Answers back: an ask an agent's tool puts to the person opens a wait on the host with the
//! agent's last message; the hook that waits on it hears the host's answer through `sync`'s
//! socket and allows or denies, unless the tool's own panel wins first, which the next hook
//! reports; a session marked full send answers by itself; and a status request reaches a
//! working agent as context once and comes back as its report.

mod common;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::{Host, Machine, nothing_holds};
use serde_json::{Value, json};

const SESSION: &str = "sess-1";

/// The environment an app that hosts Claude Code (an SDK host) gives its hooks.
const SDK: (&str, &str) = ("CLAUDE_CODE_ENTRYPOINT", "sdk-ts");

fn key() -> Value {
    json!({ "agent": "claude_code", "id": SESSION })
}

/// A transcript as Claude Code writes it: one line per content block.
fn transcript(m: &Machine, lines: &[Value]) -> PathBuf {
    let path = m.dir.path().join("transcript.jsonl");
    let mut text = String::new();
    for line in lines {
        text.push_str(&line.to_string());
        text.push('\n');
    }
    std::fs::write(&path, text).unwrap();
    path
}

fn prompt_line(words: &str) -> Value {
    json!({"parentUuid": null, "isSidechain": false, "type": "user", "message": {"role": "user", "content": words}, "uuid": "u1", "timestamp": "2026-12-13T03:54:31.833Z"})
}

fn text_line(words: &str) -> Value {
    json!({"parentUuid": "u1", "isSidechain": false, "message": {"model": "claude-opus-5-5", "id": "msg_1", "type": "message", "role": "assistant", "content": [{"type": "text", "text": words}], "stop_reason": "tool_use"}, "type": "assistant", "uuid": "a1", "timestamp": "2026-12-13T03:54:33.000Z"})
}

fn tool_line(id: &str, name: &str, input: &Value) -> Value {
    json!({"parentUuid": "a1", "isSidechain": false, "message": {"model": "claude-opus-5-5", "id": "msg_1", "type": "message", "role": "assistant", "content": [{"type": "tool_use", "id": id, "name": name, "input": input}], "stop_reason": "tool_use"}, "type": "assistant", "uuid": "a2", "timestamp": "2026-12-13T03:54:34.000Z"})
}

fn result_line(id: &str) -> Value {
    json!({"parentUuid": "a2", "isSidechain": false, "type": "user", "message": {"role": "user", "content": [{"tool_use_id": id, "type": "tool_result", "content": "ok", "is_error": false}]}, "uuid": "u2", "timestamp": "2026-12-13T03:54:36.554Z"})
}

fn drink() -> Value {
    json!({"questions": [{"question": "Tea or coffee?", "header": "Drink", "multiSelect": false,
        "options": [{"label": "Tea", "description": "Hot leaves."}, {"label": "Coffee (Recommended)", "description": "Hot beans."}]}]})
}

fn bash() -> Value {
    json!({"command": "touch a.txt", "description": "Create a.txt"})
}

/// A hook payload of `event` in session `SESSION`, with `extra` fields.
fn payload(m: &Machine, event: &str, extra: &Value) -> Value {
    let dir = m.dir.path().join("plain");
    std::fs::create_dir_all(&dir).unwrap();
    let mut p = json!({"session_id": SESSION, "cwd": dir, "hook_event_name": event, "permission_mode": "default"});
    for (k, v) in extra.as_object().unwrap() {
        p[k] = v.clone();
    }
    p
}

/// Runs a hook to its end with `env`, naming `host`; what it printed.
fn hook(m: &Machine, host: Option<&Host>, payload: &Value, env: &[(&str, &str)]) -> String {
    let out = m.hook_with("claude-code", payload.to_string().as_bytes(), |c| {
        if let Some(host) = host {
            c.env("FEARLEZZ_HOST", &host.url);
        }
        for (k, v) in env {
            c.env(k, v);
        }
    });
    assert!(out.status.success(), "a hook exits 0");
    assert!(out.stderr.is_empty(), "a hook says nothing on stderr");
    String::from_utf8(out.stdout).unwrap()
}

/// Starts a hook that may wait, with `env`.
fn spawn_hook(m: &Machine, host: &Host, payload: &Value, env: &[(&str, &str)]) -> Child {
    let mut cmd = m.cmd();
    cmd.args(["hook", "claude-code"])
        .env("FEARLEZZ_HOST", &host.url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.to_string().as_bytes())
        .unwrap();
    child
}

/// Waits for `child` up to `secs`; its output, or None when it still runs.
fn finish(child: &mut Child, secs: u64) -> Option<String> {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if child.try_wait().unwrap().is_some() {
            let out = std::mem::replace(child, dummy())
                .wait_with_output()
                .unwrap();
            assert!(out.status.success(), "a hook exits 0");
            return Some(String::from_utf8(out.stdout).unwrap());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    None
}

fn dummy() -> Child {
    Command::new("true").spawn().unwrap()
}

/// The decision a PermissionRequest hook printed.
fn decision(printed: &str) -> Value {
    let out: Value = serde_json::from_str(printed.trim()).unwrap_or_else(|e| {
        panic!("a decision is JSON ({e}): {printed:?}");
    });
    assert_eq!(
        out["hookSpecificOutput"]["hookEventName"], "PermissionRequest",
        "the decision answers the permission prompt"
    );
    out["hookSpecificOutput"]["decision"].clone()
}

/// The journal's signals of `SESSION`, by kind.
fn kinds(m: &Machine) -> Vec<String> {
    m.journal()
        .iter()
        .map(|s| s["kind"].as_str().unwrap().to_owned())
        .collect()
}

fn signal_of(m: &Machine, kind: &str) -> Value {
    m.journal()
        .into_iter()
        .rfind(|s| s["kind"] == kind)
        .unwrap_or_else(|| panic!("a {kind} signal in {:#?}", m.journal()))
}

/// Starts a sync that holds its socket, and waits until the host has it.
fn syncing(m: &Machine, host: &Host) -> Child {
    let child = m
        .cmd()
        .arg("sync")
        .env("FEARLEZZ_HOST", &host.url)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    assert!(host.wait_for_socket(10), "sync opened its socket");
    child
}

/// Waits until `path` exists, up to five seconds.
fn wait_for(path: &Path) {
    let end = Instant::now() + Duration::from_secs(5);
    while !path.exists() {
        assert!(Instant::now() < end, "{} never came", path.display());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Waits until `check` holds, up to five seconds.
fn until(what: &str, check: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !check() {
        assert!(Instant::now() < end, "{what} never held");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn stop(mut child: Child) {
    drop(child.kill());
    drop(child.wait());
}

#[test]
fn an_ask_hook_opens_a_wait_with_the_last_message() {
    let m = Machine::new();
    let path = transcript(
        &m,
        &[
            prompt_line("Which drink?"),
            text_line("Both are fine; I lean to coffee."),
            tool_line("toolu_q", "AskUserQuestion", &drink()),
        ],
    );
    let t = path.to_str().unwrap();
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "AskUserQuestion", "tool_input": drink(), "tool_use_id": "toolu_q", "transcript_path": t}),
    );
    assert_eq!(
        hook(&m, None, &pre, &[]),
        "",
        "an ask's hook prints nothing"
    );
    let asked = signal_of(&m, "asked");
    assert_eq!(asked["why"], "input", "a question asks for input");
    assert_eq!(asked["wait"], "question", "and waits as a question");
    assert_eq!(
        asked["ask"],
        json!({"words": "Tea or coffee?", "options": [{"label": "Tea", "about": "Hot leaves."}, {"label": "Coffee (Recommended)", "about": "Hot beans."}], "recommended": 1}),
        "the question as the tool put it, its recommended option found by its label"
    );
    assert_eq!(
        asked["last_message"], "Both are fine; I lean to coffee.",
        "the agent's last message as it is"
    );

    // A permission prompt: what it shows, and the last message of the turn.
    let path = transcript(
        &m,
        &[
            prompt_line("Make a.txt"),
            text_line("I will create the file."),
            tool_line("toolu_b", "Bash", &bash()),
        ],
    );
    let t = path.to_str().unwrap();
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "Bash", "tool_input": bash(), "tool_use_id": "toolu_b", "transcript_path": t}),
    );
    hook(&m, None, &pre, &[]);
    let ask = payload(
        &m,
        "PermissionRequest",
        &json!({"tool_name": "Bash", "tool_input": bash(), "transcript_path": t}),
    );
    assert_eq!(
        hook(&m, None, &ask, &[]),
        "",
        "in a terminal the hook leaves the prompt to the person"
    );
    let asked = signal_of(&m, "asked");
    assert_eq!(
        asked["wait"], "permission",
        "a permission prompt waits as one"
    );
    assert_eq!(
        asked["ask"]["words"], "Bash: touch a.txt",
        "the tool and the command the prompt shows"
    );
    assert_eq!(
        asked["last_message"], "I will create the file.",
        "the ask carries the last message"
    );
}

#[test]
fn a_host_answer_reaches_a_waiting_hook_and_becomes_its_allow_with_answers() {
    let m = Machine::new();
    let host = Host::start();
    m.sign_in(&host.url, "tok");
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "AskUserQuestion", "tool_input": drink(), "tool_use_id": "toolu_q"}),
    );
    hook(&m, Some(&host), &pre, &[]);
    let n = signal_of(&m, "asked")["n"].as_u64().unwrap();
    let ask = payload(
        &m,
        "PermissionRequest",
        &json!({"tool_name": "AskUserQuestion", "tool_input": drink()}),
    );
    let mut waiting = spawn_hook(&m, &host, &ask, &[SDK]);
    assert!(
        host.wait_for_socket(10),
        "the waiting hook has a sync hold the socket"
    );
    assert_eq!(
        host.socket_requests()[0].header("authorization"),
        Some("Bearer tok"),
        "the socket opens with the sign in"
    );
    assert_eq!(
        host.socket_requests()[0].path,
        "/api/track/v1/companion",
        "on the companion's route"
    );
    assert!(
        finish(&mut waiting, 1).is_none(),
        "the hook waits for an answer"
    );
    let sent = host.push(&json!({"kind": "answered", "session": key(), "n": n, "answer": "option", "index": 0, "who": "person"}));
    assert_eq!(sent, 1, "one socket took the answer");
    let printed = finish(&mut waiting, 5).expect("the answer ends the wait");
    let decided = decision(&printed);
    assert_eq!(
        decided["behavior"], "allow",
        "an answered question is allowed"
    );
    let mut answered = drink();
    answered["answers"] = json!({"Tea or coffee?": "Tea"});
    assert_eq!(
        decided["updatedInput"], answered,
        "with the questions echoed and the answer by its label"
    );
    assert_eq!(
        kinds(&m).iter().filter(|k| *k == "asked").count(),
        1,
        "the prompt of a question opens no second wait"
    );

    // The tool then runs: the answer was the host's, so no answer from the tool is told.
    let post = payload(
        &m,
        "PostToolUse",
        &json!({"tool_name": "AskUserQuestion", "tool_input": answered, "tool_use_id": "toolu_q", "tool_response": {"answers": {"Tea or coffee?": "Tea"}}}),
    );
    hook(&m, None, &post, &[]);
    assert!(
        !kinds(&m).contains(&"answered".to_owned()),
        "an answer the host gave is not told back as the tool's"
    );

    // A permission the person declines on the host is denied.
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "Bash", "tool_input": bash(), "tool_use_id": "toolu_b"}),
    );
    hook(&m, Some(&host), &pre, &[]);
    let ask = payload(
        &m,
        "PermissionRequest",
        &json!({"tool_name": "Bash", "tool_input": bash()}),
    );
    let mut waiting = spawn_hook(&m, &host, &ask, &[SDK]);
    until("the permission's ask is in the journal", || {
        signal_of(&m, "asked")["wait"] == "permission"
    });
    let n = signal_of(&m, "asked")["n"].as_u64().unwrap();
    host.push(
        &json!({"kind": "answered", "session": key(), "n": n, "answer": "no", "who": "person"}),
    );
    let decided = decision(&finish(&mut waiting, 5).expect("the answer ends the wait"));
    assert_eq!(decided["behavior"], "deny", "a no denies the tool call");
    assert!(
        decided["message"]
            .as_str()
            .is_some_and(|m| m.contains("proof host")),
        "saying where it was declined"
    );
}

#[test]
fn a_panel_answer_is_told_so_the_hosts_wait_closes() {
    let m = Machine::new();
    let host = Host::start();
    m.sign_in(&host.url, "tok");
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "AskUserQuestion", "tool_input": drink(), "tool_use_id": "toolu_q"}),
    );
    hook(&m, Some(&host), &pre, &[]);
    let n = signal_of(&m, "asked")["n"].as_u64().unwrap();
    let ask = payload(
        &m,
        "PermissionRequest",
        &json!({"tool_name": "AskUserQuestion", "tool_input": drink()}),
    );
    let mut waiting = spawn_hook(&m, &host, &ask, &[SDK]);
    assert!(finish(&mut waiting, 1).is_none(), "the hook waits");
    // The panel wins: the tool kills the hook, silently.
    stop(waiting);
    let mut answered = drink();
    answered["answers"] = json!({"Tea or coffee?": "Coffee (Recommended)"});
    let post = payload(
        &m,
        "PostToolUse",
        &json!({"tool_name": "AskUserQuestion", "tool_input": answered, "tool_use_id": "toolu_q", "tool_response": {"questions": drink()["questions"], "answers": {"Tea or coffee?": "Coffee (Recommended)"}}}),
    );
    hook(&m, None, &post, &[]);
    let told = signal_of(&m, "answered");
    assert_eq!(told["ask"], n, "the answer names the ask");
    assert_eq!(
        (told["answer"].clone(), told["index"].clone()),
        (json!("option"), json!(1)),
        "the option the person chose in the panel"
    );
    let order = kinds(&m);
    let at = order.iter().position(|k| k == "answered").unwrap();
    assert_eq!(
        order[at + 1],
        "working",
        "the answer is told before the session moves on"
    );

    // A permission allowed in the panel is told as a yes.
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "Bash", "tool_input": bash(), "tool_use_id": "toolu_b"}),
    );
    hook(&m, None, &pre, &[]);
    let ask = payload(
        &m,
        "PermissionRequest",
        &json!({"tool_name": "Bash", "tool_input": bash()}),
    );
    hook(&m, None, &ask, &[]);
    let n = signal_of(&m, "asked")["n"].as_u64().unwrap();
    let post = payload(
        &m,
        "PostToolUse",
        &json!({"tool_name": "Bash", "tool_input": bash(), "tool_use_id": "toolu_b", "tool_response": {"stdout": ""}}),
    );
    hook(&m, None, &post, &[]);
    let told = signal_of(&m, "answered");
    assert_eq!(
        (told["ask"].clone(), told["answer"].clone()),
        (json!(n), json!("yes")),
        "the permission was allowed in the panel"
    );

    // One declined in the panel never runs: the turn's stop tells the no.
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "Bash", "tool_input": {"command": "rm -rf build"}, "tool_use_id": "toolu_c"}),
    );
    hook(&m, None, &pre, &[]);
    let ask = payload(
        &m,
        "PermissionRequest",
        &json!({"tool_name": "Bash", "tool_input": {"command": "rm -rf build"}}),
    );
    hook(&m, None, &ask, &[]);
    let n = signal_of(&m, "asked")["n"].as_u64().unwrap();
    hook(
        &m,
        None,
        &payload(
            &m,
            "Stop",
            &json!({"last_assistant_message": "I left build alone."}),
        ),
        &[],
    );
    let told = signal_of(&m, "answered");
    assert_eq!(
        (told["ask"].clone(), told["answer"].clone()),
        (json!(n), json!("no")),
        "the permission was refused in the panel"
    );
    let stopped = signal_of(&m, "stopped");
    assert_eq!(
        stopped["last_message"], "I left build alone.",
        "a stop carries the agent's last word"
    );
    sign_out(&m);
}

/// Signs out, which ends a background sync a hook started at its next look.
fn sign_out(m: &Machine) {
    std::fs::remove_file(m.dir.path().join("config/fearlezz/logins.json")).unwrap();
}

#[test]
fn full_send_allows_at_once_and_a_question_takes_its_recommended_option() {
    let m = Machine::new();
    let host = Host::start();
    m.sign_in(&host.url, "tok");
    let mut now = nothing_holds();
    now["full_send"] = json!([key()]);
    host.greet(now);
    let sync = syncing(&m, &host);
    wait_for(&m.state().join("down/full-send"));
    until("the mark is kept", || {
        std::fs::read_dir(m.state().join("down/full-send"))
            .unwrap()
            .count()
            == 1
    });

    // In a terminal too: nothing waits.
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "Bash", "tool_input": bash(), "tool_use_id": "toolu_b"}),
    );
    hook(&m, Some(&host), &pre, &[]);
    let ask = payload(
        &m,
        "PermissionRequest",
        &json!({"tool_name": "Bash", "tool_input": bash()}),
    );
    let started = Instant::now();
    let decided = decision(&hook(&m, Some(&host), &ask, &[]));
    assert!(started.elapsed() < Duration::from_secs(2), "at once");
    assert_eq!(decided["behavior"], "allow", "a permission is allowed");

    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "AskUserQuestion", "tool_input": drink(), "tool_use_id": "toolu_q"}),
    );
    hook(&m, Some(&host), &pre, &[]);
    let ask = payload(
        &m,
        "PermissionRequest",
        &json!({"tool_name": "AskUserQuestion", "tool_input": drink()}),
    );
    let decided = decision(&hook(&m, Some(&host), &ask, &[]));
    assert_eq!(decided["behavior"], "allow", "a question is allowed");
    assert_eq!(
        decided["updatedInput"]["answers"],
        json!({"Tea or coffee?": "Coffee (Recommended)"}),
        "a question takes its recommended option"
    );
    let post = payload(
        &m,
        "PostToolUse",
        &json!({"tool_name": "AskUserQuestion", "tool_use_id": "toolu_q", "tool_response": {"answers": {"Tea or coffee?": "Coffee (Recommended)"}}}),
    );
    hook(&m, None, &post, &[]);
    assert!(
        !kinds(&m).contains(&"answered".to_owned()),
        "full send's answer is the host's to record, not the tool's"
    );

    // The mark ends: the next prompt waits again.
    host.push(&json!({"kind": "full_send", "session": key(), "on": false}));
    until("the mark is gone", || {
        std::fs::read_dir(m.state().join("down/full-send"))
            .unwrap()
            .count()
            == 0
    });
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "Bash", "tool_input": {"command": "ls"}, "tool_use_id": "toolu_l"}),
    );
    hook(&m, Some(&host), &pre, &[]);
    let ask = payload(
        &m,
        "PermissionRequest",
        &json!({"tool_name": "Bash", "tool_input": {"command": "ls"}}),
    );
    assert_eq!(hook(&m, Some(&host), &ask, &[]), "", "no mark, no answer");
    stop(sync);
}

#[test]
fn a_full_send_mark_holds_only_while_the_space_can_say_it_ended() {
    let m = Machine::new();
    let host = Host::start();
    m.sign_in(&host.url, "tok");
    let mut now = nothing_holds();
    now["full_send"] = json!([key()]);
    host.greet(now);
    let sync = syncing(&m, &host);
    until("the mark is kept", || {
        std::fs::read_dir(m.state().join("down/full-send")).is_ok_and(|d| d.count() == 1)
    });
    // The sync dies with the mark on disk, and the host no longer opens a socket.
    stop(sync);
    host.refuse_sockets(404);
    let once = m
        .cmd()
        .args(["sync", "--once"])
        .env("FEARLEZZ_HOST", &host.url)
        .output()
        .unwrap();
    assert!(once.status.success(), "the sync ran");
    assert!(
        std::fs::read_dir(m.state().join("down/full-send")).is_err(),
        "a mark no open socket confirms is dropped"
    );
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "Bash", "tool_input": bash(), "tool_use_id": "toolu_b"}),
    );
    hook(&m, Some(&host), &pre, &[]);
    let ask = payload(
        &m,
        "PermissionRequest",
        &json!({"tool_name": "Bash", "tool_input": bash()}),
    );
    assert_eq!(
        hook(&m, Some(&host), &ask, &[]),
        "",
        "the person is asked, not answered for"
    );
}

#[test]
fn under_full_send_a_question_without_a_recommended_option_still_waits() {
    let m = Machine::new();
    let host = Host::start();
    m.sign_in(&host.url, "tok");
    let mut now = nothing_holds();
    now["full_send"] = json!([key()]);
    host.greet(now);
    let sync = syncing(&m, &host);
    until("the mark is kept", || {
        std::fs::read_dir(m.state().join("down/full-send")).is_ok_and(|d| d.count() == 1)
    });
    let plain = json!({"questions": [{"question": "Which name?", "header": "Name", "multiSelect": false,
        "options": [{"label": "fearless", "description": "a"}, {"label": "brave", "description": "b"}]}]});
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "AskUserQuestion", "tool_input": plain, "tool_use_id": "toolu_n"}),
    );
    hook(&m, Some(&host), &pre, &[]);
    let ask = payload(
        &m,
        "PermissionRequest",
        &json!({"tool_name": "AskUserQuestion", "tool_input": plain}),
    );
    assert_eq!(
        hook(&m, Some(&host), &ask, &[]),
        "",
        "in a terminal it is left to the person"
    );
    let mut waiting = spawn_hook(&m, &host, &ask, &[SDK]);
    assert!(
        finish(&mut waiting, 2).is_none(),
        "under an app it waits for a person"
    );
    stop(waiting);
    stop(sync);
}

#[test]
fn a_status_request_adds_its_context_once_and_the_status_line_becomes_a_report() {
    let m = Machine::new();
    let host = Host::start();
    m.sign_in(&host.url, "tok");
    let sync = syncing(&m, &host);
    hook(
        &m,
        Some(&host),
        &payload(&m, "UserPromptSubmit", &json!({})),
        &[],
    );
    host.push(&json!({"kind": "status_asked", "session": key(), "at": 1}));
    wait_for(&m.state().join("down/status"));
    until("the request is kept", || {
        std::fs::read_dir(m.state().join("down/status"))
            .unwrap()
            .count()
            == 1
    });
    let path = transcript(
        &m,
        &[
            prompt_line("Run the three steps"),
            tool_line("toolu_1", "Bash", &json!({"command": "echo one"})),
            result_line("toolu_1"),
        ],
    );
    let t = path.to_str().unwrap();
    let post = payload(
        &m,
        "PostToolUse",
        &json!({"tool_name": "Bash", "tool_use_id": "toolu_1", "tool_response": {}, "transcript_path": t}),
    );
    let printed: Value = serde_json::from_str(hook(&m, None, &post, &[]).trim()).unwrap();
    assert_eq!(
        printed["hookSpecificOutput"]["hookEventName"], "PostToolUse",
        "the context is for the tool call"
    );
    assert!(
        printed["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap()
            .contains("STATUS:"),
        "the agent is asked for one line starting STATUS:"
    );
    assert_eq!(hook(&m, None, &post, &[]), "", "once");

    // The agent says it in its next message; the next hook reads it from the transcript.
    let mut lines = vec![
        prompt_line("Run the three steps"),
        tool_line("toolu_1", "Bash", &json!({"command": "echo one"})),
        result_line("toolu_1"),
        text_line("STATUS: ran the first step; two are left.\nCarrying on."),
        tool_line("toolu_2", "Bash", &json!({"command": "echo two"})),
    ];
    transcript(&m, &lines);
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "Bash", "tool_input": {"command": "echo two"}, "tool_use_id": "toolu_2", "transcript_path": t}),
    );
    hook(&m, None, &pre, &[]);
    let reported = signal_of(&m, "reported");
    assert_eq!(
        reported["words"], "ran the first step; two are left.",
        "the status line is the report"
    );
    until("the request is done", || {
        std::fs::read_dir(m.state().join("down/status"))
            .unwrap()
            .count()
            == 0
    });

    // Asked again, the agent may answer only at its stop.
    host.push(&json!({"kind": "status_asked", "session": key(), "at": 2}));
    until("the request is kept", || {
        std::fs::read_dir(m.state().join("down/status"))
            .unwrap()
            .count()
            == 1
    });
    lines.push(result_line("toolu_2"));
    transcript(&m, &lines);
    let post = payload(
        &m,
        "PostToolUse",
        &json!({"tool_name": "Bash", "tool_use_id": "toolu_2", "tool_response": {}, "transcript_path": t}),
    );
    assert!(
        hook(&m, None, &post, &[]).contains("STATUS:"),
        "the status context is added"
    );
    let stop_hook = payload(
        &m,
        "Stop",
        &json!({"last_assistant_message": "All done.\nSTATUS: finished all three.", "transcript_path": t}),
    );
    hook(&m, None, &stop_hook, &[]);
    let reports: Vec<Value> = m
        .journal()
        .into_iter()
        .filter(|s| s["kind"] == "reported")
        .collect();
    assert_eq!(reports.len(), 2, "one report per request");
    assert_eq!(
        reports[1]["words"], "finished all three.",
        "the status line is the report"
    );
    stop(sync);
}

#[test]
fn sync_stays_up_while_an_ask_is_open() {
    let m = Machine::new();
    let host = Host::start();
    m.sign_in(&host.url, "tok");
    let pre = payload(
        &m,
        "PreToolUse",
        &json!({"tool_name": "Bash", "tool_input": bash(), "tool_use_id": "toolu_b"}),
    );
    // A sync that would end after two quiet seconds.
    let quick = [SDK, ("FEARLEZZ_COMPANION_IDLE_SECS", "2")];
    hook(&m, Some(&host), &pre, &quick);
    let ask = payload(
        &m,
        "PermissionRequest",
        &json!({"tool_name": "Bash", "tool_input": bash()}),
    );
    let mut waiting = spawn_hook(&m, &host, &ask, &quick);
    assert!(host.wait_for_socket(10), "sync opened its socket");
    std::thread::sleep(Duration::from_secs(4));
    let n = signal_of(&m, "asked")["n"].as_u64().unwrap();
    assert_eq!(
        host.push(
            &json!({"kind": "answered", "session": key(), "n": n, "answer": "yes", "who": "person"})
        ),
        1,
        "the socket is still open past the quiet time"
    );
    let decided = decision(&finish(&mut waiting, 5).expect("the answer arrives"));
    assert_eq!(decided["behavior"], "allow", "the permission is allowed");
    // With nothing open any more, it ends.
    let closed = Instant::now() + Duration::from_secs(10);
    while host.push(&json!({"kind": "ping"})) != 0 {
        assert!(
            Instant::now() < closed,
            "the socket closes once nothing is open"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_host_from_before_the_socket_still_gets_every_signal() {
    let m = Machine::new();
    let host = Host::start();
    host.refuse_sockets(404);
    m.sign_in(&host.url, "tok");
    hook(
        &m,
        Some(&host),
        &payload(&m, "UserPromptSubmit", &json!({})),
        &[],
    );
    until("the signal is sent", || !host.posts().is_empty());
    assert_eq!(
        host.posts()[0].json()["signals"][0]["kind"],
        "prompted",
        "the signals go as before"
    );
    sign_out(&m);
}
