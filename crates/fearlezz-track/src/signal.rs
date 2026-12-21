//! A signal: one moment of an agent session as an agent tool's hook saw it.

use serde::{Deserialize, Serialize};

use crate::effort::{EffortRef, LinkKind, Source};
use crate::wait::{Answer, Question, WaitKind};

/// The agent tool a session runs in. One the host does not know yet reads as `Other`, so a
/// newer companion never breaks an older host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Agent {
    /// Anthropic's Claude Code.
    ClaudeCode,
    /// OpenAI's Codex.
    Codex,
    /// Google's Antigravity.
    Antigravity,
    /// Cursor.
    Cursor,
    /// One this build does not know.
    #[serde(other)]
    Other,
}

/// A session as its agent tool names it: the tool and the tool's own session id.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct SessionKey {
    /// The agent tool.
    pub agent: Agent,
    /// The tool's own id of the session.
    pub id: String,
}

/// What kind of moment a signal is. A hook of the agent's tool sees the first seven; the agent
/// tells the rest, and what it tells never closes a wait.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    /// The session started or resumed.
    Started,
    /// A person sent a prompt: a turn of the agent begins.
    Prompted,
    /// The agent is at work (a tool ran). The companion sends these sparingly, as a heartbeat.
    Working,
    /// The agent stopped in the middle of its turn to ask the person something: a wait opens.
    /// An older companion sends only `why`.
    Asked {
        /// What it asked.
        why: Ask,
        /// What the wait is for, when not what `why` says (a question, a permission).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        wait: Option<WaitKind>,
        /// The ask, as the tool put it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ask: Option<Question>,
        /// The agent's last chat message before it asked, as it is.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        last_message: Option<String>,
    },
    /// The person answered an ask in the agent's tool, as its hooks saw.
    Answered {
        /// The `n` of the ask's signal.
        ask: u64,
        /// The answer.
        #[serde(flatten)]
        answer: Answer,
    },
    /// The agent's turn ended: the next move is the person's. An older companion sends no
    /// message.
    Stopped {
        /// The agent's last chat message of its turn, as it is: its last word while it is idle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        last_message: Option<String>,
    },
    /// The session ended.
    Ended,
    /// Told: the agent's status, its latest word on what it does.
    Reported {
        /// What it says.
        words: String,
    },
    /// Told: the session's title, as its chat is named. Only the person's own space keeps it.
    Titled {
        /// The title.
        title: String,
    },
    /// Told: the session works on an effort.
    Attached {
        /// The effort.
        effort: EffortRef,
    },
    /// Told: one effort links to another.
    Linked {
        /// The subject.
        from: EffortRef,
        /// How it links.
        link: LinkKind,
        /// The object.
        to: EffortRef,
    },
    /// Told: the agent asks for its session to be marked full send; a wait opens for the
    /// person, who alone approves it.
    FullSendRequested {
        /// Why, in the agent's words.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        words: Option<String>,
    },
}

impl Kind {
    /// A stop with no last message, as a hook that sees none sends it.
    pub fn stopped() -> Kind {
        Kind::Stopped { last_message: None }
    }

    /// An ask that says only what it asked, as a hook that sees no more sends it.
    pub fn asked(why: Ask) -> Kind {
        Kind::Asked {
            why,
            wait: None,
            ask: None,
            last_message: None,
        }
    }

    /// How a signal of this kind is found: seen by a hook, or told by the agent.
    pub fn source(&self) -> Source {
        match self {
            Kind::Started
            | Kind::Prompted
            | Kind::Working
            | Kind::Asked { .. }
            | Kind::Answered { .. }
            | Kind::Stopped { .. }
            | Kind::Ended => Source::Seen,
            Kind::Reported { .. }
            | Kind::Titled { .. }
            | Kind::Attached { .. }
            | Kind::Linked { .. }
            | Kind::FullSendRequested { .. } => Source::Told,
        }
    }

    /// Whether the session moving to this moment shows that an earlier ask its tool put to
    /// the person was settled there: the agent works, asks again, stops or ends. Only what a
    /// hook saw moves a session on.
    pub fn moves_on(&self) -> bool {
        match self {
            Kind::Started
            | Kind::Prompted
            | Kind::Working
            | Kind::Asked { .. }
            | Kind::Stopped { .. }
            | Kind::Ended => true,
            Kind::Answered { .. }
            | Kind::Reported { .. }
            | Kind::Titled { .. }
            | Kind::Attached { .. }
            | Kind::Linked { .. }
            | Kind::FullSendRequested { .. } => false,
        }
    }

    /// The wait a signal of this kind opens, if it opens one: its kind, the ask and the last
    /// message.
    pub fn opens(&self) -> Option<(WaitKind, Question, Option<String>)> {
        match self {
            Kind::Asked {
                why,
                wait,
                ask,
                last_message,
            } => {
                let kind = wait.unwrap_or(match why {
                    Ask::Permission => WaitKind::Permission,
                    Ask::Input => WaitKind::Question,
                });
                Some((kind, ask.clone().unwrap_or_default(), last_message.clone()))
            }
            Kind::FullSendRequested { words } => Some((
                WaitKind::FullSend,
                Question {
                    words: words.clone().unwrap_or_default(),
                    options: Vec::new(),
                    recommended: None,
                },
                None,
            )),
            Kind::Started
            | Kind::Prompted
            | Kind::Working
            | Kind::Answered { .. }
            | Kind::Stopped { .. }
            | Kind::Ended
            | Kind::Reported { .. }
            | Kind::Titled { .. }
            | Kind::Attached { .. }
            | Kind::Linked { .. } => None,
        }
    }
}

/// What an agent asked the person mid turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    /// To allow a tool call.
    Permission,
    /// An answer or more input.
    Input,
}

/// Where a session works, as far as the companion can tell without sending a path: the GitHub
/// repository of its folder's `origin` (`owner/name`), its branch, and the folder's own name.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Place {
    /// The GitHub repository of the folder's `origin`, `owner/name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// The branch checked out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// The folder's own name, never its path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
}

/// One moment of a session. `n` counts up from 1 within the session on the machine that saw
/// it, so the host keeps each signal once however often it is sent; `at` is when, in
/// milliseconds since the epoch on that machine's clock.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Signal {
    /// The session it is of.
    pub session: SessionKey,
    /// Its place in the session, from 1.
    pub n: u64,
    /// When, in milliseconds since the epoch.
    pub at: i64,
    /// What kind of moment it was.
    #[serde(flatten)]
    pub kind: Kind,
    /// Where the session worked then, when the companion could tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// The session that started this one (a subagent's parent), when the agent tool says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<SessionKey>,
}

/// What the companion sends in one call: signals of any sessions, oldest first. The companion
/// names its version in the call's `User-Agent`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Batch {
    /// The signals, oldest first.
    pub signals: Vec<Signal>,
}

/// What the host answers a batch: how many signals were new and how many it already had.
/// Either way every signal of the batch is kept, so the companion may drop them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Accepted {
    /// Signals the host did not have yet.
    pub new: usize,
    /// Signals it already had.
    pub known: usize,
}
