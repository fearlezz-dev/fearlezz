//! Agent hooks: how Fearlezz tells an agent, while it works, that it skipped the proof. Each
//! agent runs `fearlezz setup hook <agent> <event>` and reads the answer in its own format.
//! The hooks are guardrails, never the boundary: CI is. So a hook that cannot judge says
//! nothing, and lets the agent go on.

use std::path::PathBuf;

use anyhow::{Result, anyhow};
use clap::ValueEnum;
use serde_json::{Value, json};

use crate::config::Config;
use crate::names::Named;
use crate::state::Next;

/// What a session start hook that failed tells the agent. No single quote, since the hook
/// prints it from a single quoted shell word.
const HOOK_FAILED: &str = "fearlezz setup hook failed, so Fearlezz could not say where the work \
                           stands. An older Fearlezz may be first on PATH, or none is \
                           installed: check which -a fearlezz and fearlezz --version, and tell \
                           the developer.";

/// An agent whose hooks Fearlezz writes and answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Agent {
    Claude,
    Codex,
    Cursor,
}

impl Named for Agent {
    const NAMES: &'static [(&'static str, Agent)] = &[
        ("claude", Agent::Claude),
        ("codex", Agent::Codex),
        ("cursor", Agent::Cursor),
    ];
}

/// The moments Fearlezz hooks into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Event {
    SessionStart,
    BeforeShell,
    AfterShell,
    Stop,
}

impl Agent {
    /// The hooks this agent reads, as its settings file has them. A hook that fails never
    /// blocks the agent: the session start's tells it, in the agent's own answer, that the
    /// hook failed and how to find out why (an older Fearlezz first on PATH has no `setup
    /// hook`); every other ends in `|| true`.
    pub(crate) fn settings(self) -> Value {
        let command = |event: &str| {
            let hook = format!("fearlezz setup hook {} {event}", self.name());
            if event != "session-start" {
                return format!("{hook} || true");
            }
            let told = render(
                self,
                Event::SessionStart,
                Answer::Context(HOOK_FAILED.into()),
            )
            .map(|answer| answer.to_string())
            .unwrap_or_default();
            format!("{hook} || printf '%s\\n' '{told}'")
        };
        match self {
            Agent::Claude | Agent::Codex => {
                let handler =
                    |event: &str| json!([{ "type": "command", "command": command(event) }]);
                json!({ "hooks": {
                    "SessionStart": [{ "hooks": handler("session-start") }],
                    "PreToolUse": [{ "matcher": "Bash", "hooks": handler("before-shell") }],
                    "PostToolUse": [{ "matcher": "Bash", "hooks": handler("after-shell") }],
                    "Stop": [{ "hooks": handler("stop") }],
                }})
            }
            // Cursor's afterShellExecution has no answer that reaches the agent.
            Agent::Cursor => json!({
                "version": 1,
                "hooks": {
                    "sessionStart": [{ "command": command("session-start") }],
                    "beforeShellExecution": [{ "command": command("before-shell") }],
                    "stop": [{ "command": command("stop"), "loop_limit": 1 }],
                },
            }),
        }
    }

    /// Puts the project's own hooks of `file`, the agent's settings file as it is, into
    /// `wanted`, what Fearlezz is about to write there: each event is one list, and merging
    /// replaces a list whole. An event whose list the config names itself stays as it says.
    /// Fails when `file` holds something else where such a list belongs, which would be lost.
    pub(crate) fn keep_project_hooks(self, file: &Value, wanted: &mut Value) -> Result<()> {
        let shipped = self.settings();
        let events = shipped.get("hooks").and_then(Value::as_object);
        for (event, own) in events.into_iter().flatten() {
            let Some(list) = wanted.get_mut("hooks").and_then(|h| h.get_mut(event)) else {
                continue;
            };
            if list == own
                && let Some([entry]) = list.as_array().map(Vec::as_slice)
                && let Some(there) = event_list(file, event)?
            {
                *list = Value::Array(beside(there, entry));
            }
        }
        Ok(())
    }
}

/// The list `file` has for `event`, if any; an error naming the first thing on the way to it
/// that has another shape.
fn event_list<'a>(file: &'a Value, event: &str) -> Result<Option<&'a [Value]>> {
    let wrong = |what: &str, value: &Value, wanted: &str| {
        let is = match value {
            Value::Null => "null",
            Value::Bool(_) => "true or false",
            Value::Number(_) => "a number",
            Value::String(_) => "text",
            Value::Array(_) => "a list",
            Value::Object(_) => "an object",
        };
        anyhow!(
            "{what} is {is}, not {wanted}, so Fearlezz's hooks would overwrite it; correct it by \
             hand, then run fearlezz setup sync"
        )
    };
    let keys = file
        .as_object()
        .ok_or_else(|| wrong("the file", file, "an object"))?;
    let Some(hooks) = keys.get("hooks") else {
        return Ok(None);
    };
    let events = hooks
        .as_object()
        .ok_or_else(|| wrong("hooks", hooks, "an object"))?;
    let Some(list) = events.get(event) else {
        return Ok(None);
    };
    let entries = list
        .as_array()
        .ok_or_else(|| wrong(&format!("hooks.{event}"), list, "a list"))?;
    Ok(Some(entries))
}

/// `there`, one event's list, with `own`, Fearlezz's entry, in it once: where its first one was,
/// else at the end. An entry is a hook (Cursor) or a group of them under a matcher (Claude Code,
/// Codex). A group the project shares with Fearlezz's hook keeps both, unless the hook would not
/// run there as Fearlezz means it.
fn beside(there: &[Value], own: &Value) -> Vec<Value> {
    let own_hook = hooks_of(own).and_then(<[Value]>::first).unwrap_or(own);
    let call = command_of(own_hook)
        .split(" || ")
        .next()
        .unwrap_or_default();
    let is_own = |hook: &Value| only_calls(command_of(hook), call);
    let mut out = Vec::new();
    let mut placed = false;
    for entry in there {
        let hooks = hooks_of(entry).unwrap_or(std::slice::from_ref(entry));
        if !hooks.iter().any(is_own) {
            out.push(entry.clone());
        } else if hooks.iter().all(is_own) {
            if !placed {
                out.push(own.clone());
                placed = true;
            }
        } else {
            let fits = around_hooks(entry) == around_hooks(own);
            let mut kept = Vec::new();
            for hook in hooks {
                if !is_own(hook) {
                    kept.push(hook.clone());
                } else if fits && !placed {
                    kept.push(own_hook.clone());
                    placed = true;
                }
            }
            let mut group = entry.clone();
            if let Some(hooks) = group.get_mut("hooks") {
                *hooks = Value::Array(kept);
            }
            out.push(group);
        }
    }
    if !placed {
        out.push(own.clone());
    }
    out
}

/// The hooks of a group, when `entry` is one.
fn hooks_of(entry: &Value) -> Option<&[Value]> {
    entry.get("hooks")?.as_array().map(Vec::as_slice)
}

/// What a group says beside its hooks, such as its matcher.
fn around_hooks(group: &Value) -> Vec<(&String, &Value)> {
    let mut around: Vec<_> = group
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, _)| *key != "hooks")
        .collect();
    around.sort_by_key(|(key, _)| *key);
    around
}

fn command_of(hook: &Value) -> &str {
    hook.get("command")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// Whether `command` does nothing but `call`: alone, or as this or an older Fearlezz wrote it,
/// with `|| true` or with `|| printf` of one single quoted word. One that does more may be the
/// project's, which only a person can tell.
fn only_calls(command: &str, call: &str) -> bool {
    command.strip_prefix(call).is_some_and(|rest| {
        rest.is_empty()
            || rest == " || true"
            || rest
                .strip_prefix(r" || printf '%s\n' '")
                .and_then(|told| told.strip_suffix('\''))
                .is_some_and(|told| !told.contains('\''))
    })
}

/// What the agent's hook input says, in the terms Fearlezz judges.
pub(crate) struct Input {
    /// The project folder, when the input names one.
    pub dir: Option<PathBuf>,
    pub command: Option<String>,
    /// The agent is already going on because a stop hook asked it to.
    pub again: bool,
}

impl Input {
    pub(crate) fn parse(agent: Agent, text: &str) -> Input {
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        let text = |at: &str| v.pointer(at).and_then(Value::as_str).map(String::from);
        match agent {
            Agent::Claude | Agent::Codex => Input {
                dir: text("/cwd").map(PathBuf::from),
                command: text("/tool_input/command"),
                again: v
                    .pointer("/stop_hook_active")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            },
            Agent::Cursor => Input {
                dir: text("/workspace_roots/0")
                    .or_else(|| std::env::var("CURSOR_PROJECT_DIR").ok())
                    .map(PathBuf::from),
                command: text("/command"),
                again: v
                    .pointer("/loop_count")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    > 0,
            },
        }
    }
}

/// What Fearlezz knows about the work, for judging a hook.
pub(crate) struct Work {
    pub name: String,
    /// The change touches files outside `no_proof`.
    pub needs_proof: bool,
    pub now: String,
    pub next: Next,
    /// A question with something to look at still waits for the developer.
    pub asked: bool,
    /// Notes people left on the proof host that are still open.
    pub open_notes: usize,
    /// How this Fearlezz is behind its proof host, asked only at a session start.
    pub behind: Option<String>,
    /// Workarounds this Fearlezz makes unneeded, looked for only at a session start.
    pub workarounds: Option<String>,
}

pub(crate) enum Answer {
    Nothing,
    /// Something the agent should know.
    Context(String),
    /// The command must not run.
    Deny(String),
    /// The agent must not stop yet.
    KeepGoing(String),
}

/// What Fearlezz tells the agent at `event`.
pub(crate) fn judge(config: &Config, work: &Work, event: Event, input: &Input) -> Answer {
    let command = input.command.as_deref().unwrap_or("");
    match event {
        Event::SessionStart => {
            let behind = work
                .behind
                .as_ref()
                .map(|b| format!(" Update: {b}."))
                .unwrap_or_default();
            let workarounds = work
                .workarounds
                .as_ref()
                .map(|w| format!(" Workaround: {w}."))
                .unwrap_or_default();
            Answer::Context(format!(
                "This repository proves work with Fearlezz (see the fearlezz skill); only \
                 fearlezz run counts as proof. Journal {}: {}. next: {}{behind}{workarounds}",
                work.name, work.now, work.next
            ))
        }
        // Proof the base branch requires is weakened only by a person who read why.
        Event::BeforeShell if merges_past_checks(command) => Answer::Deny(
            "Fearlezz: merging past the required checks is for a person to do, after reading \
             why they fail. Ask the developer: fearlezz say ask \"<question>\""
                .into(),
        ),
        Event::BeforeShell
            if work.needs_proof && opens_pull_request(command) && work.next != Next::Ready =>
        {
            Answer::Deny(format!(
                "Fearlezz: a pull request that is not a draft needs the work ready to merge. Open \
                 it with --draft, or first: {}",
                work.next
            ))
        }
        Event::BeforeShell => Answer::Nothing,
        Event::AfterShell => match check_run_by_hand(config, command) {
            Some(id) => Answer::Context(format!(
                "Fearlezz: that ran the {id} check's command by hand. It is quick feedback, not \
                 proof; fearlezz run {id} records it in the journal."
            )),
            None => Answer::Nothing,
        },
        Event::Stop if !input.again && work.open_notes > 0 => {
            let (notes, them) = match work.open_notes {
                1 => ("1 open note".to_owned(), "it"),
                n => (format!("{n} open notes"), "them"),
            };
            Answer::KeepGoing(format!(
                "Fearlezz: the proof host holds {notes} a person left on this work. Read {them} \
                 with fearlezz --notes and settle {them}, or ask the developer: fearlezz say ask \
                 \"<question>\""
            ))
        }
        Event::Stop if !input.again && matches!(work.next, Next::Notes(_)) => Answer::KeepGoing(
            format!("Fearlezz: the developer answered. next: {}", work.next),
        ),
        Event::Stop
            if input.again
                || matches!(work.next, Next::Waiting(_) | Next::Ready)
                || !work.needs_proof =>
        {
            Answer::Nothing
        }
        Event::Stop if work.asked => Answer::KeepGoing(format!(
            "Fearlezz: this work is not proven yet, and your question to the developer is still \
             open. next: {}. If nothing is left that cannot change what they look at, stop.",
            work.next
        )),
        Event::Stop => Answer::KeepGoing(format!(
            "Fearlezz: this work is not proven yet. next: {}. If only the developer can decide, \
             run fearlezz say ask \"<question>\" and stop.",
            work.next
        )),
    }
}

/// The answer as `agent` reads it on stdout; `None` prints nothing.
pub(crate) fn render(agent: Agent, event: Event, answer: Answer) -> Option<Value> {
    match agent {
        Agent::Claude | Agent::Codex => match answer {
            Answer::Nothing => None,
            Answer::Context(text) => {
                let name = match event {
                    Event::SessionStart => "SessionStart",
                    Event::BeforeShell => "PreToolUse",
                    Event::AfterShell => "PostToolUse",
                    Event::Stop => "Stop",
                };
                Some(json!({ "hookSpecificOutput": {
                    "hookEventName": name,
                    "additionalContext": text,
                }}))
            }
            Answer::Deny(text) => Some(json!({ "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": text,
            }})),
            Answer::KeepGoing(text) => Some(json!({ "decision": "block", "reason": text })),
        },
        // Cursor blocks a shell command whose hook prints no valid answer, so it always gets
        // one.
        Agent::Cursor => Some(match answer {
            Answer::Deny(text) => json!({
                "permission": "deny",
                "user_message": text,
                "agent_message": text,
            }),
            Answer::KeepGoing(text) => json!({ "followup_message": text }),
            Answer::Context(text) if event == Event::SessionStart => {
                json!({ "additional_context": text })
            }
            Answer::Nothing | Answer::Context(_) if event == Event::BeforeShell => {
                json!({ "permission": "allow" })
            }
            Answer::Nothing | Answer::Context(_) => json!({}),
        }),
    }
}

/// The simple commands of a shell line, each as its words without leading `NAME=value`.
fn commands(line: &str) -> Vec<Vec<&str>> {
    line.split(['\n', ';', '|', '&'])
        .map(|part| {
            part.split_whitespace()
                .skip_while(|w| w.contains('=') && !w.starts_with('-'))
                .collect::<Vec<_>>()
        })
        .filter(|words| !words.is_empty())
        .collect()
}

/// `gh pr merge --admin`, which merges whatever the required checks say.
fn merges_past_checks(line: &str) -> bool {
    commands(line).iter().any(|w| match w.as_slice() {
        ["gh", "pr", "merge", rest @ ..] => rest.contains(&"--admin"),
        _ => false,
    })
}

/// `gh pr create` without `--draft`, or `gh pr ready` without `--undo`.
fn opens_pull_request(line: &str) -> bool {
    commands(line).iter().any(|w| match w.as_slice() {
        ["gh", "pr", "create", rest @ ..] => !rest.iter().any(|a| matches!(*a, "--draft" | "-d")),
        ["gh", "pr", "ready", rest @ ..] => !rest.contains(&"--undo"),
        _ => false,
    })
}

/// The check whose command (its last step, the one whose result is the proof), by its first
/// two words, the line ran outside Fearlezz. A step before it only prepares, so running it
/// by hand to look at the work is no attempt at proof.
fn check_run_by_hand(config: &Config, line: &str) -> Option<String> {
    let commands = commands(line);
    if commands.iter().any(|w| w.first() == Some(&"fearlezz")) {
        return None;
    }
    config
        .checks
        .iter()
        .filter(|c| c.builtin.is_none())
        .find(|c| {
            c.command.steps.last().is_some_and(|step| {
                let start: Vec<&str> = step.split_whitespace().take(2).collect();
                start.len() == 2 && commands.iter().any(|w| w.starts_with(&start))
            })
        })
        .map(|c| c.id.clone())
}

/// Every other `fearlezz` on PATH older than this one, with the version it says it is. Agents
/// and hooks run the first `fearlezz` on PATH, which need not be this one. Each answers
/// `--version` within a short budget; one that cannot is passed over.
pub(crate) fn older_on_path() -> Vec<(PathBuf, String)> {
    let mine = crate::version::Version::parse(crate::version::OURS);
    let this = std::env::current_exe().and_then(std::fs::canonicalize).ok();
    let mut seen = Vec::new();
    let mut older = Vec::new();
    let path = std::env::var_os("PATH").unwrap_or_default();
    // A relative entry (empty or `.`) would run a `fearlezz` of the current folder.
    for dir in std::env::split_paths(&path).filter(|dir| dir.is_absolute()) {
        let candidate = dir.join("fearlezz");
        let Ok(real) = std::fs::canonicalize(&candidate) else {
            continue;
        };
        if this.as_ref() == Some(&real) || seen.contains(&real) || !executable(&real) {
            continue;
        }
        seen.push(real);
        let said = crate::process::read(
            std::process::Command::new(&candidate).arg("--version"),
            Some(std::time::Duration::from_secs(2)),
        );
        let Some(theirs) = said.ok().and_then(|out| {
            let text = String::from_utf8_lossy(&out).into_owned();
            text.split_whitespace().nth(1).map(str::to_owned)
        }) else {
            continue;
        };
        if crate::version::Version::parse(&theirs) < mine {
            older.push((candidate, theirs));
        }
    }
    older
}

/// A file anyone may run.
fn executable(path: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}
