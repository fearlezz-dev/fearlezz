//! `hook <agent>`: an agent tool's hook payload on stdin becomes a signal in the journal, and
//! for two hooks, an answer to the tool.
//!
//! An agent tool waits for its hooks and may read what they print as instructions, so this face
//! never fails, never talks to the network and prints only the two answers a tool asks of it:
//! a permission prompt's decision, when the host answered it or the session is marked full send
//! (`PermissionRequest`), and once per status request the context that asks the agent for its
//! status (`PostToolUse`). Whatever goes wrong, the signal is dropped and the hook exits 0.
//!
//! A permission prompt's hook waits for the host's answer only where the tool shows its own
//! prompt beside it and takes the first answer, cancelling the other: Claude Code under an app
//! that hosts it (any entrypoint but the terminal's). In a terminal the hook answers only at
//! once, since a hook that waits would hold the terminal's prompt back.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use fearlezz_track::{Agent, Ask, Kind, SessionKey, WaitKind};
use serde_json::{Value, json};

use crate::ask::{self, Open, QUESTION_TOOL};
use crate::{dirs, down, journal, place, transcript};

/// The most of a payload read: a tool's input or answer can be large, and only a few small
/// fields are of use.
const MAX_PAYLOAD: u64 = 16 * 1024 * 1024;

/// How often a waiting hook looks for the host's answer.
const POLL: Duration = Duration::from_millis(250);

/// What the agent is told when the person asks for its status.
const STATUS_ASKED: &str = "The developer asked for a status update from the proof host. After this step, write one line in chat that starts with 'STATUS:' saying what you are doing and what is left, then carry on.";

/// What a hook says about a session, before it is numbered and placed.
#[derive(Debug, PartialEq)]
pub(crate) struct Moment {
    pub session: SessionKey,
    pub kind: Kind,
    pub parent: Option<SessionKey>,
    pub cwd: Option<PathBuf>,
}

/// Runs the hook of `agent`, a name as the setup entries write it; what it answers the tool.
pub(crate) fn run(agent: &str) -> Option<String> {
    // A panic must neither print nor fail the agent's hook.
    std::panic::set_hook(Box::new(|_| {}));
    std::panic::catch_unwind(|| {
        // The payload is read whole before anything else, whatever the agent: a hook that
        // exits before its agent tool has written the payload breaks the tool's pipe.
        let payload = read_payload();
        let (Some(agent), Some(payload)) = (agent_named(agent), payload) else {
            return None;
        };
        keep(agent, &payload)
    })
    .ok()
    .flatten()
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

/// One hook: its payload and what it is about.
struct Hook<'a> {
    agent: Agent,
    payload: &'a Value,
    state: PathBuf,
    moment: Moment,
    event: &'a str,
    tool: Option<&'a str>,
    id: Option<&'a str>,
    input: Value,
    transcript: Option<PathBuf>,
}

/// The events that end a turn or a session.
fn ends_turn(event: &str) -> bool {
    matches!(event, "Stop" | "Interrupt" | "SubagentStop" | "SessionEnd")
}

/// One hook's work: what the tool's running says of an ask the person answered in its panel,
/// the moment itself, then what the hook answers the tool.
fn keep(agent: Agent, payload: &Value) -> Option<String> {
    let text = |key: &str| {
        payload
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    };
    let hook = Hook {
        agent,
        payload,
        state: dirs::state()?,
        moment: moment(agent, payload)?,
        event: text("hook_event_name")?,
        tool: text("tool_name"),
        id: text("tool_use_id"),
        input: payload.get("tool_input").cloned().unwrap_or(Value::Null),
        transcript: text("transcript_path")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute()),
    };
    hook.seen_in_tool();
    let answer = hook.happened();
    hook.status(answer)
}

impl Hook<'_> {
    fn session(&self) -> &SessionKey {
        &self.moment.session
    }

    fn text(&self, key: &str) -> Option<&str> {
        self.payload
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    }

    /// Appends `kind` to the journal and has a sync send it; its `n` when it was kept.
    fn append(&self, kind: Kind) -> Option<u64> {
        let cwd = self.moment.cwd.as_deref();
        let placed = || cwd.and_then(place::of);
        let n = journal::append(
            &self.state,
            self.session().clone(),
            kind,
            self.moment.parent.clone(),
            placed,
        )
        .ok()??;
        start_sync(&self.state);
        Some(n)
    }

    /// What the tool's running says of an ask this machine did not decide, where the panel won:
    /// told before the moment that moves the session on.
    fn seen_in_tool(&self) {
        let (state, session) = (&self.state, self.session());
        match self.event {
            "PreToolUse" => {
                if let (Some(tool), Some(id)) = (self.tool, self.id) {
                    ask::about_to_run(state, session, tool, &self.input, id);
                }
            }
            "PostToolUse" | "PostToolUseFailure" => {
                let open = self.id.and_then(|id| ask::take(state, session, id));
                if let Some(open) = open.filter(|o| !o.decided) {
                    let seen = if self.event == "PostToolUse" {
                        ask::seen_in_tool(&open, self.payload)
                    } else {
                        // It ran and failed: a permission was given; a question says nothing.
                        (open.tool != QUESTION_TOOL).then_some(fearlezz_track::Answer::Yes)
                    };
                    if let Some(answer) = seen {
                        self.append(Kind::Answered {
                            ask: open.n,
                            answer,
                        });
                    }
                }
            }
            event if ends_turn(event) => {
                // A permission whose tool call the turn ended without running was declined in
                // the panel. One whose call is unknown says nothing.
                for open in ask::take_all(state, session) {
                    if !open.decided && open.tool != QUESTION_TOOL && open.id.is_some() {
                        self.append(Kind::Answered {
                            ask: open.n,
                            answer: fearlezz_track::Answer::No,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    /// The moment itself, and for a permission prompt its decision when there is one; none
    /// for an ask that could not be kept.
    fn happened(&self) -> Option<String> {
        let (state, session) = (&self.state, self.session());
        let last = || {
            self.transcript
                .as_deref()
                .and_then(transcript::last_message)
        };
        match (self.event, self.tool) {
            ("PreToolUse", Some(QUESTION_TOOL)) => {
                let n = self.append(asked(QUESTION_TOOL, &self.input, last()))?;
                let open = Open {
                    n,
                    tool: QUESTION_TOOL.to_owned(),
                    input: ask::input_hash(&self.input),
                    id: self.id.map(str::to_owned),
                    questions: Some(self.input.clone()),
                    decided: false,
                };
                ask::opened(state, session, open);
                None
            }
            ("PermissionRequest", Some(tool)) => {
                let open = match ask::find(state, session, tool, &self.input) {
                    // A question its PreToolUse already asked.
                    Some(open) if tool == QUESTION_TOOL => open,
                    _ => {
                        let n = self.append(asked(tool, &self.input, last()))?;
                        let open = Open {
                            n,
                            tool: tool.to_owned(),
                            input: ask::input_hash(&self.input),
                            id: ask::call_id(state, session, tool, &self.input),
                            questions: (tool == QUESTION_TOOL).then(|| self.input.clone()),
                            decided: false,
                        };
                        ask::opened(state, session, open.clone());
                        open
                    }
                };
                decide(state, session, &open, &self.input, waits(self.agent))
            }
            _ => {
                self.append(self.moment.kind.clone());
                None
            }
        }
    }

    /// A status request of the session: the agent's `STATUS:` line once it said it, else, on
    /// its next tool step, the context that asks for it; `answer` is what the hook answers
    /// already.
    fn status(&self, answer: Option<String>) -> Option<String> {
        let (state, session) = (&self.state, self.session());
        let Some(mut status) = down::status(state, session) else {
            return answer;
        };
        let stopped = ends_turn(self.event);
        let said = if stopped {
            self.text("last_assistant_message")
                .and_then(transcript::status_line)
        } else {
            status.told.as_ref().and_then(|told| {
                transcript::status_after(self.transcript.as_deref()?, told.from.unwrap_or(0))
            })
        };
        if let Some(words) = said {
            self.append(Kind::Reported { words });
            down::clear_status(state, session);
        } else if stopped {
            // Its turn ended without the line: its last word answers instead.
            down::clear_status(state, session);
        } else if status.told.is_none() && self.event == "PostToolUse" && answer.is_none() {
            status.told = Some(down::Told {
                from: self.transcript.as_deref().and_then(transcript::len),
            });
            if down::set_status(state, session, &status).is_ok() {
                return Some(
                    json!({"hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": STATUS_ASKED}})
                        .to_string(),
                );
            }
        }
        answer
    }
}

/// The ask a prompt for `tool` with `input` puts to the person, with the agent's last message.
fn asked(tool: &str, input: &Value, last_message: Option<String>) -> Kind {
    if tool == QUESTION_TOOL {
        Kind::Asked {
            why: Ask::Input,
            wait: Some(WaitKind::Question),
            ask: Some(ask::question(input)),
            last_message,
        }
    } else {
        Kind::Asked {
            why: Ask::Permission,
            wait: Some(WaitKind::Permission),
            ask: Some(ask::permission(tool, input)),
            last_message,
        }
    }
}

/// Whether a permission prompt's hook of `agent` may wait for the host: only where the tool
/// shows its own prompt beside the hook and takes the first answer.
fn waits(agent: Agent) -> bool {
    agent == Agent::ClaudeCode
        && std::env::var("CLAUDE_CODE_ENTRYPOINT").is_ok_and(|e| !e.is_empty() && e != "cli")
}

/// The answer a permission prompt's hook gives for `open`: the host's answer, else full send's,
/// waiting for them when `waits`, until the ask is settled another way or the tool ends the
/// hook. None leaves the prompt to the person.
fn decide(
    state: &Path,
    session: &SessionKey,
    open: &Open,
    input: &Value,
    waits: bool,
) -> Option<String> {
    let mut held = None;
    for tick in 0u64.. {
        let decision = down::answer(state, session, open.n)
            .and_then(|given| ask::from_answer(open, input, &given.answer))
            .or_else(|| {
                down::full_send(state, session)
                    .then(|| ask::by_full_send(&open.tool, input))
                    .flatten()
            });
        if let Some(decision) = decision {
            ask::decided(state, session, open.n);
            return Some(ask::printed(&decision));
        }
        if !waits || ask::find(state, session, &open.tool, input).is_none_or(|o| o.n != open.n) {
            return None;
        }
        // The socket stays open while this hook holds its wait, and a sync runs to hold it.
        if tick % 20 == 0 {
            held = down::hold_wait(state, session, open.n).ok().or(held);
            start_sync(state);
        }
        std::thread::sleep(POLL);
    }
    None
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
        "PreToolUse" if text("tool_name") == Some("AskUserQuestion") => Kind::asked(Ask::Input),
        "PreToolUse" | "PostToolUse" | "PostToolUseFailure" => Kind::Working,
        "PermissionRequest" => Kind::asked(Ask::Permission),
        // Idle after a turn says nothing its stop did not; other notifications are not about
        // the session's standing.
        "Notification" => match text("notification_type")? {
            "permission_prompt" => Kind::asked(Ask::Permission),
            "elicitation_dialog" | "elicitation_url_dialog" => Kind::asked(Ask::Input),
            _ => return None,
        },
        "Stop" | "Interrupt" => Kind::Stopped {
            last_message: text("last_assistant_message")
                .map(|m| transcript::cut(m, transcript::LONGEST_MESSAGE)),
        },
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
fn start_sync(state: &Path) {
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
