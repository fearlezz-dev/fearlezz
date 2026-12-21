//! The way back: what the person's space tells their companion over its one socket, so a hook
//! that waits on an ask learns the answer, a session marked full send answers by itself, and an
//! agent at work is asked for its status. And what the space answers the person who asks a
//! session for its status.

use serde::{Deserialize, Serialize};

use crate::session::{Session, Standing};
use crate::signal::{Kind, SessionKey, Signal};
use crate::wait::{Answer, Who};

/// What the space tells the companion. Each message says how things stand, never what to do
/// once, so one that comes twice changes nothing. One a companion does not know yet reads as
/// `Other`, which it passes over.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Down {
    /// First on every connection: what holds now, which replaces what the companion held.
    Now {
        /// The sessions marked full send.
        full_send: Vec<SessionKey>,
        /// The answers given on the host of the asks still open in the agents' tools.
        answers: Vec<Delivered>,
        /// The open status requests.
        status: Vec<StatusAsk>,
    },
    /// An ask was answered on the host.
    Answered(Delivered),
    /// A session was marked full send (`on`), or the mark ended.
    FullSend {
        /// The session.
        session: SessionKey,
        /// Whether it is marked now.
        on: bool,
    },
    /// The person asks a session for a status update.
    StatusAsked(StatusAsk),
    /// One this build does not know.
    #[serde(other)]
    Other,
}

/// An answer given on the host to an ask a session's tool put to the person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Delivered {
    /// The session that asked.
    pub session: SessionKey,
    /// The place in the session of the signal that asked.
    pub n: u64,
    /// The answer.
    #[serde(flatten)]
    pub answer: Answer,
    /// Who gave it: the person, or full send by its rule.
    #[serde(flatten)]
    pub who: Who,
}

/// The person's request for a session's status, open until the session reports.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct StatusAsk {
    /// The session asked.
    pub session: SessionKey,
    /// When it was asked, in milliseconds since the epoch.
    pub at: i64,
}

/// What the space answers a request for a session's status.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum StatusAnswer {
    /// The session is at work: the request is kept and told to its companion now or when it
    /// next connects, and the agent reports after its current step.
    Delivered,
    /// The session is not at work (its turn ended, it asks, or it went quiet): its last word.
    Idle {
        /// The agent's last chat message, when its companion sent one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        last_word: Option<String>,
    },
    /// The session ended: its last word.
    Ended {
        /// The agent's last chat message, when its companion sent one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        last_word: Option<String>,
    },
    /// The session reported since it last moved on: that report still stands.
    Reported {
        /// What it said.
        words: String,
        /// When, in milliseconds since the epoch.
        at: i64,
    },
}

impl StatusAnswer {
    /// What a request for the status of the session `signals` are of finds at `now`: its last
    /// word when it ended or is not at work, the report it gave since it last moved on, else
    /// `Delivered`, which the caller makes true by telling the companion.
    pub fn of(signals: &[Signal], now: i64) -> StatusAnswer {
        let mut ordered: Vec<&Signal> = signals.iter().collect();
        ordered.sort_by_key(|s| s.n);
        let last_word = ordered.iter().rev().find_map(|s| match &s.kind {
            Kind::Stopped { last_message } | Kind::Asked { last_message, .. } => {
                last_message.clone()
            }
            Kind::Started
            | Kind::Prompted
            | Kind::Working
            | Kind::Answered { .. }
            | Kind::Ended
            | Kind::Reported { .. }
            | Kind::Titled { .. }
            | Kind::Attached { .. }
            | Kind::Linked { .. }
            | Kind::FullSendRequested { .. } => None,
        });
        match Session::derive(signals, now).map(|s| s.standing) {
            Some(Standing::Ended) => return StatusAnswer::Ended { last_word },
            Some(Standing::NeedsYou { .. } | Standing::Quiet) => {
                return StatusAnswer::Idle { last_word };
            }
            Some(Standing::Working) | None => {}
        }
        let moved = ordered
            .iter()
            .rev()
            .find(|s| s.kind.moves_on())
            .map_or(0, |s| s.n);
        let report = ordered.iter().rev().find_map(|s| match &s.kind {
            Kind::Reported { words } if s.n > moved => Some((words.clone(), s.at)),
            Kind::Started
            | Kind::Prompted
            | Kind::Working
            | Kind::Asked { .. }
            | Kind::Answered { .. }
            | Kind::Stopped { .. }
            | Kind::Ended
            | Kind::Reported { .. }
            | Kind::Titled { .. }
            | Kind::Attached { .. }
            | Kind::Linked { .. }
            | Kind::FullSendRequested { .. } => None,
        });
        match report {
            Some((words, at)) => StatusAnswer::Reported { words, at },
            None => StatusAnswer::Delivered,
        }
    }
}
