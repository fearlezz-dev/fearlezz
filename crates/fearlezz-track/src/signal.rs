//! A signal: one moment of an agent session as an agent tool's hook saw it.

use serde::{Deserialize, Serialize};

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

/// What kind of moment a signal is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Kind {
    /// The session started or resumed.
    Started,
    /// A person sent a prompt: a turn of the agent begins.
    Prompted,
    /// The agent is at work (a tool ran). The companion sends these sparingly, as a heartbeat.
    Working,
    /// The agent stopped in the middle of its turn to ask the person something.
    Asked {
        /// What it asked.
        why: Ask,
    },
    /// The agent's turn ended: the next move is the person's.
    Stopped,
    /// The session ended.
    Ended,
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
