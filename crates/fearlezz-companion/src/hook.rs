//! `hook <agent>`: an agent tool's hook payload on stdin becomes a signal in the journal.
//!
//! An agent tool waits for its hooks and may read what they print as instructions, so this face
//! never prints, never fails and never talks to the network: whatever goes wrong, the signal is
//! dropped and the hook exits 0.

use std::io::Read as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use fearlezz_track::{Agent, Ask, Kind, SessionKey};
use serde_json::Value;

use crate::{dirs, journal, place};

/// The most of a payload read: a tool's input or answer can be large, and only a few small
/// fields are of use.
const MAX_PAYLOAD: u64 = 16 * 1024 * 1024;

/// What a hook says about a session, before it is numbered and placed.
#[derive(Debug, PartialEq)]
pub(crate) struct Moment {
    pub session: SessionKey,
    pub kind: Kind,
    pub parent: Option<SessionKey>,
    pub cwd: Option<PathBuf>,
}

/// Runs the hook of `agent`, a name as the setup entries write it.
pub(crate) fn run(agent: &str) {
    // A panic must neither print nor fail the agent's hook.
    std::panic::set_hook(Box::new(|_| {}));
    drop(std::panic::catch_unwind(|| {
        // The payload is read whole before anything else, whatever the agent: a hook that
        // exits before its agent tool has written the payload breaks the tool's pipe.
        let payload = read_payload();
        if let (Some(agent), Some(payload)) = (agent_named(agent), payload) {
            keep(agent, &payload);
        }
    }));
}

/// The payload on stdin, read to its end; None when it is no JSON.
fn read_payload() -> Option<Value> {
    let mut input = Vec::new();
    let mut stdin = std::io::stdin().lock();
    (&mut stdin)
        .take(MAX_PAYLOAD)
        .read_to_end(&mut input)
        .ok()?;
    // What is past the most read is drained unread, so the tool's write still ends.
    std::io::copy(&mut stdin, &mut std::io::sink()).ok()?;
    serde_json::from_slice(&input).ok()
}

fn agent_named(name: &str) -> Option<Agent> {
    match name {
        "claude-code" => Some(Agent::ClaudeCode),
        "codex" => Some(Agent::Codex),
        _ => None,
    }
}

fn keep(agent: Agent, payload: &Value) -> Option<()> {
    let moment = moment(agent, payload)?;
    let state = dirs::state()?;
    let cwd = moment.cwd;
    let placed = || cwd.as_deref().and_then(place::of);
    if journal::append(&state, moment.session, moment.kind, moment.parent, placed).ok()? {
        start_sync(&state);
    }
    Some(())
}

/// The moment a hook payload of `agent` says, or None for one that says nothing the board
/// shows. Claude Code and Codex share their hooks' names and fields; a subagent's hooks carry
/// its parent's `session_id` and its own `agent_id`, so a subagent is a session of its own.
pub(crate) fn moment(agent: Agent, payload: &Value) -> Option<Moment> {
    let text = |key: &str| {
        payload
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    };
    let own = SessionKey {
        agent,
        id: text("session_id")?.to_owned(),
    };
    let sub = text("agent_id").map(|id| SessionKey {
        agent,
        id: id.to_owned(),
    });
    let event = text("hook_event_name")?;
    let kind = match event {
        "SessionStart" | "SubagentStart" => Kind::Started,
        "UserPromptSubmit" => Kind::Prompted,
        // Claude Code asks the person its questions through a tool of its own.
        "PreToolUse" if text("tool_name") == Some("AskUserQuestion") => {
            Kind::Asked { why: Ask::Input }
        }
        "PreToolUse" | "PostToolUse" | "PostToolUseFailure" => Kind::Working,
        "PermissionRequest" => Kind::Asked {
            why: Ask::Permission,
        },
        // Idle after a turn says nothing its stop did not; other notifications are not about
        // the session's standing.
        "Notification" => match text("notification_type")? {
            "permission_prompt" => Kind::Asked {
                why: Ask::Permission,
            },
            "elicitation_dialog" | "elicitation_url_dialog" => Kind::Asked { why: Ask::Input },
            _ => return None,
        },
        "Stop" | "Interrupt" => Kind::Stopped,
        "SubagentStop" | "SessionEnd" => Kind::Ended,
        _ => return None,
    };
    let subagent_event = matches!(event, "SubagentStart" | "SubagentStop");
    if subagent_event && sub.is_none() {
        return None;
    }
    let parent = (event == "SubagentStart").then(|| own.clone());
    Some(Moment {
        session: sub.unwrap_or(own),
        kind,
        parent,
        cwd: text("cwd").map(PathBuf::from).filter(|p| p.is_absolute()),
    })
}

/// Starts a `sync` apart from the agent when the person is signed in, the host did not refuse
/// that sign in and none runs, without waiting for it; it outlives this hook.
fn start_sync(state: &std::path::Path) {
    let Some(stamp) = dirs::login_stamp() else {
        return;
    };
    if journal::refused(state, &stamp)
        || dirs::login(&dirs::host()).is_none()
        || journal::syncing(state)
    {
        return;
    }
    let Ok(me) = std::env::current_exe() else {
        return;
    };
    let mut cmd = Command::new(me);
    cmd.arg("sync")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        // A group of its own, so the agent ending its hook's group leaves it running.
        cmd.process_group(0);
    }
    drop(cmd.spawn());
}
