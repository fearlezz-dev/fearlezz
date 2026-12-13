//! A session as the board shows it, derived from its signals and nothing stored beside them.

use serde::{Deserialize, Serialize};

use crate::effort::Report;
use crate::signal::{Ask, Kind, Place, SessionKey, Signal};

/// How long a working session may say nothing before it reads as quiet: the agent tool may
/// have closed without its last hook, or the machine slept.
pub const QUIET_MS: i64 = 30 * 60 * 1000;

/// How long a session whose turn ended keeps asking for the person before it reads as quiet:
/// a turn nobody took up for a day is set aside, not waiting.
pub const TURN_MS: i64 = 24 * 60 * 60 * 1000;

/// Where a session stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "standing", rename_all = "snake_case")]
pub enum Standing {
    /// The agent is at work.
    Working,
    /// The agent waits for the person.
    NeedsYou {
        /// What it needs.
        why: Need,
    },
    /// Nothing for a while: working without a word for `QUIET_MS`, or a turn not taken up for
    /// `TURN_MS`.
    Quiet,
    /// The session ended.
    Ended,
}

/// What a session needs from the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Need {
    /// To allow a tool call, mid turn.
    Permission,
    /// An answer or more input, mid turn.
    Input,
    /// The agent's turn ended: a look at what it did, or the next prompt.
    Turn,
}

/// One session as the board shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Session {
    /// Which session.
    pub key: SessionKey,
    /// Where it works now: each part as the newest signal that named it says.
    pub place: Place,
    /// The session that started it, when its agent tool said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<SessionKey>,
    /// When its first signal was.
    pub started: i64,
    /// When its newest signal was.
    pub last: i64,
    /// Where it stands.
    #[serde(flatten)]
    pub standing: Standing,
    /// Since when it stands where it stands.
    pub since: i64,
    /// How many prompts the person sent it.
    pub turns: u32,
    /// Its title, as its chat is named, when the agent said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The agent's latest word on what it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word: Option<Report>,
}

impl Session {
    /// The session `signals` are of, as it stands at `now` (milliseconds since the epoch).
    /// The signals may come in any order and more than once; they are read in the order of
    /// `n`. None for no signals.
    pub fn derive(signals: &[Signal], now: i64) -> Option<Session> {
        let mut ordered: Vec<&Signal> = signals.iter().collect();
        ordered.sort_by_key(|s| s.n);
        ordered.dedup_by_key(|s| s.n);
        let first = *ordered.first()?;
        let mut session = Session {
            key: first.session.clone(),
            place: Place::default(),
            parent: None,
            started: first.at,
            last: first.at,
            standing: Standing::Working,
            since: first.at,
            turns: 0,
            title: None,
            word: None,
        };
        for signal in ordered {
            session.read(signal);
        }
        session.settle(now);
        Some(session)
    }

    fn read(&mut self, signal: &Signal) {
        self.started = self.started.min(signal.at);
        self.last = self.last.max(signal.at);
        if let Some(place) = &signal.place {
            self.place.repository = place.repository.clone().or(self.place.repository.take());
            self.place.branch = place.branch.clone().or(self.place.branch.take());
            self.place.folder = place.folder.clone().or(self.place.folder.take());
        }
        if signal.parent.is_some() {
            self.parent.clone_from(&signal.parent);
        }
        let standing = match &signal.kind {
            Kind::Started | Kind::Working | Kind::Answered { .. } => Standing::Working,
            Kind::Prompted => {
                self.turns += 1;
                Standing::Working
            }
            Kind::Asked { why, .. } => Standing::NeedsYou {
                why: match why {
                    Ask::Permission => Need::Permission,
                    Ask::Input => Need::Input,
                },
            },
            Kind::Stopped { .. } => Standing::NeedsYou { why: Need::Turn },
            Kind::Ended => Standing::Ended,
            // What the agent tells leaves where it stands as it was.
            Kind::Reported { words } => {
                self.word = Some(Report {
                    session: signal.session.clone(),
                    at: signal.at,
                    words: words.clone(),
                });
                return;
            }
            Kind::Titled { title } => {
                self.title = Some(title.clone());
                return;
            }
            Kind::Attached { .. } | Kind::Linked { .. } | Kind::FullSendRequested { .. } => {
                return;
            }
        };
        // A heartbeat keeps a session at work without moving since when.
        if standing != self.standing || signal.kind == Kind::Prompted {
            self.standing = standing;
            self.since = signal.at;
        }
    }

    /// Time alone moves a session to quiet, since the moment it went quiet; it never moves one
    /// that asks mid turn or ended.
    fn settle(&mut self, now: i64) {
        let went_quiet = match self.standing {
            Standing::Working => self.last + QUIET_MS,
            Standing::NeedsYou { why: Need::Turn } => self.since + TURN_MS,
            Standing::NeedsYou { .. } | Standing::Quiet | Standing::Ended => return,
        };
        if now >= went_quiet {
            self.standing = Standing::Quiet;
            self.since = went_quiet;
        }
    }
}
