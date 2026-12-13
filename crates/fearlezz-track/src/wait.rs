//! A wait: something a session needs from the person, until it is answered or the session moves
//! on. The person's inbox is every open wait, by kind, oldest first.

use serde::{Deserialize, Serialize};

use crate::signal::{Kind, SessionKey};

/// What a wait is for. The inbox groups waits by kind, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum WaitKind {
    /// A question the agent asked through its tool's own question tool.
    Question,
    /// A tool call its tool asks the person to allow.
    Permission,
    /// A pull request ready to merge.
    Merge,
    /// A proof weaker than its base requires, to accept or not.
    Accept,
    /// Pictures that changed, to look at.
    Look,
    /// Something only the person can do, by hand.
    ByHand,
    /// The agent asks for its session to be marked full send.
    FullSend,
}

impl WaitKind {
    /// Every kind, in the inbox's order.
    pub const ALL: [WaitKind; 7] = [
        WaitKind::Question,
        WaitKind::Permission,
        WaitKind::Merge,
        WaitKind::Accept,
        WaitKind::Look,
        WaitKind::ByHand,
        WaitKind::FullSend,
    ];

    /// How a wait of this kind is answered.
    pub fn closes(self) -> Closes {
        match self {
            WaitKind::Question => Closes::Choice,
            WaitKind::Permission
            | WaitKind::Merge
            | WaitKind::Accept
            | WaitKind::Look
            | WaitKind::ByHand
            | WaitKind::FullSend => Closes::YesNo,
        }
    }

    /// Whether the session moving on in its tool settles a wait of this kind: only an ask the
    /// tool itself put to the person (its question tool, a permission prompt), which the person
    /// answered there once the agent works again.
    pub fn settled_in_tool(self) -> bool {
        matches!(self, WaitKind::Question | WaitKind::Permission)
    }
}

/// How a wait is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Closes {
    /// One of its options, or words of the person's own.
    Choice,
    /// Yes or no: allow, merge, accept, looks right, done, full send.
    YesNo,
}

/// One option of an ask.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Choice {
    /// The option as the agent put it.
    pub label: String,
    /// What it means, when the agent said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
}

/// The ask itself, as the agent's tool put it to the person.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Question {
    /// The question, or what a permission prompt asks to allow, in the tool's words.
    #[serde(default)]
    pub words: String,
    /// Its options, when it has some.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<Choice>,
    /// The option the agent recommends, by its place in `options`, from 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended: Option<u32>,
}

/// An answer to a wait.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "answer", rename_all = "snake_case")]
pub enum Answer {
    /// One of the ask's options, by its place from 0.
    Option {
        /// Its place in the ask's options.
        index: u32,
    },
    /// Words of the person's own.
    Words {
        /// What they said.
        words: String,
    },
    /// Yes: allow, merge, accept, looks right, done, full send.
    Yes,
    /// No.
    No,
}

/// Which rule of full send answered a wait by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    /// A permission prompt is allowed.
    Allow,
    /// A question takes the option the agent recommends.
    Recommended,
    /// A merge, a weaker proof, pictures or full send itself is approved.
    Approve,
}

/// Who answered a wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "who", rename_all = "snake_case")]
pub enum Who {
    /// The person.
    Person,
    /// Full send, by its rule, since the session is marked so.
    FullSend {
        /// The rule that chose the answer.
        rule: Rule,
    },
}

/// Where a wait was answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Where {
    /// On the proof host.
    Host,
    /// In the agent's own tool, as its hooks saw it.
    Tool,
}

/// How a wait closed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "how", rename_all = "snake_case")]
pub enum Closed {
    /// It was answered.
    Answered {
        /// The answer.
        #[serde(flatten)]
        answer: Answer,
        /// Who answered.
        #[serde(flatten)]
        who: Who,
        /// Where.
        #[serde(rename = "where")]
        place: Where,
        /// When, in milliseconds since the epoch.
        at: i64,
    },
    /// The session moved on in its tool without the answer being seen: the person answered
    /// there, or the ask was set aside; or it ended with its request for full send open.
    MovedOn {
        /// When, in milliseconds since the epoch.
        at: i64,
    },
}

/// One wait.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Wait {
    /// Its id in the person's space.
    pub id: u64,
    /// The session that waits.
    pub session: SessionKey,
    /// The place in the session of the signal that opened it.
    pub n: u64,
    /// What it is for.
    pub kind: WaitKind,
    /// The ask, as the agent's tool put it.
    pub ask: Question,
    /// The agent's last chat message before it asked, as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_message: Option<String>,
    /// Since when it waits, in milliseconds since the epoch.
    pub since: i64,
    /// How it is answered.
    pub closes: Closes,
    /// How it closed; none while it is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<Closed>,
    /// Counts up from 1 with each change; an answer names the version it answers.
    pub version: u64,
}

/// Why an answer was not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The wait closed before: the first answer won.
    Closed,
    /// The wait changed since the version the answer names.
    Stale,
    /// The answer does not fit how the wait is answered.
    Unfit,
}

impl Wait {
    /// A wait opened now, at version 1.
    pub fn open(
        id: u64,
        session: SessionKey,
        n: u64,
        kind: WaitKind,
        ask: Question,
        last_message: Option<String>,
        since: i64,
    ) -> Wait {
        Wait {
            id,
            session,
            n,
            kind,
            ask,
            last_message,
            since,
            closes: kind.closes(),
            closed: None,
            version: 1,
        }
    }

    /// Whether it still waits.
    pub fn is_open(&self) -> bool {
        self.closed.is_none()
    }

    /// Whether `answer` is one this wait takes.
    pub fn fits(&self, answer: &Answer) -> bool {
        match (self.closes, answer) {
            (Closes::Choice, Answer::Option { index }) => {
                usize::try_from(*index).is_ok_and(|i| i < self.ask.options.len())
            }
            (Closes::Choice, Answer::Words { words }) => !words.trim().is_empty(),
            (Closes::YesNo, Answer::Yes | Answer::No) => true,
            (Closes::Choice, Answer::Yes | Answer::No)
            | (Closes::YesNo, Answer::Option { .. } | Answer::Words { .. }) => false,
        }
    }

    /// Takes `answer` for the wait at `version`: the first answer wins and closes it.
    pub fn answer(
        &mut self,
        answer: Answer,
        who: Who,
        place: Where,
        version: u64,
        at: i64,
    ) -> Result<(), Refused> {
        if !self.is_open() {
            return Err(Refused::Closed);
        }
        if version != self.version {
            return Err(Refused::Stale);
        }
        if !self.fits(&answer) {
            return Err(Refused::Unfit);
        }
        self.closed = Some(Closed::Answered {
            answer,
            who,
            place,
            at,
        });
        self.version += 1;
        Ok(())
    }

    /// Closes the wait as answered in the tool, as its hooks saw: only an ask the tool itself
    /// put to the person (a question, a permission), only with an answer that fits it, and
    /// never over an answer already given. What only the person may approve (a merge, a weaker
    /// proof, pictures, full send, something by hand) is never answered by what a tool says.
    pub fn answered_in_tool(&mut self, answer: Answer, at: i64) -> bool {
        if !self.is_open() || !self.kind.settled_in_tool() || !self.fits(&answer) {
            return false;
        }
        self.closed = Some(Closed::Answered {
            answer,
            who: Who::Person,
            place: Where::Tool,
            at,
        });
        self.version += 1;
        true
    }

    /// Closes the wait because its session moved on to the moment `by` (seen by a hook, see
    /// `Kind::moves_on`): an ask the tool put to the person settles once the session goes on,
    /// and a request for full send once the session ended, since nothing is left to mark.
    pub fn moved_on(&mut self, by: &Kind, at: i64) -> bool {
        let settles = by.moves_on()
            && (self.kind.settled_in_tool()
                || (self.kind == WaitKind::FullSend && *by == Kind::Ended));
        if !self.is_open() || !settles {
            return false;
        }
        self.closed = Some(Closed::MovedOn { at });
        self.version += 1;
        true
    }

    /// The answer full send gives this wait by itself, with the rule that chose it: a
    /// permission is allowed, a question takes the recommended option, and a merge, a weaker
    /// proof, pictures or a request for full send are approved. None for what only the person
    /// can do: a question with no recommended option, or something by hand.
    pub fn by_full_send(&self) -> Option<(Answer, Rule)> {
        match self.kind {
            WaitKind::Permission => Some((Answer::Yes, Rule::Allow)),
            WaitKind::Question => {
                let index = self.ask.recommended?;
                let fits = usize::try_from(index).is_ok_and(|i| i < self.ask.options.len());
                fits.then_some((Answer::Option { index }, Rule::Recommended))
            }
            WaitKind::Merge | WaitKind::Accept | WaitKind::Look | WaitKind::FullSend => {
                Some((Answer::Yes, Rule::Approve))
            }
            WaitKind::ByHand => None,
        }
    }
}

/// The waits of one kind in the inbox, oldest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Group {
    /// Their kind.
    pub kind: WaitKind,
    /// The waits, oldest first.
    pub waits: Vec<Wait>,
}

/// What needs the person: every open wait, grouped by kind in `WaitKind::ALL`'s order, each
/// group oldest first. A kind with no open wait has no group.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Inbox {
    /// When it was read, in milliseconds since the epoch.
    pub now: i64,
    /// The groups.
    pub groups: Vec<Group>,
}

impl Inbox {
    /// The inbox of `waits` at `now`; closed waits are left out.
    pub fn of(waits: impl IntoIterator<Item = Wait>, now: i64) -> Inbox {
        let mut open: Vec<Wait> = waits.into_iter().filter(Wait::is_open).collect();
        open.sort_by_key(|w| (w.since, w.id));
        let groups = WaitKind::ALL
            .into_iter()
            .filter_map(|kind| {
                let waits: Vec<Wait> = open.iter().filter(|w| w.kind == kind).cloned().collect();
                (!waits.is_empty()).then_some(Group { kind, waits })
            })
            .collect();
        Inbox { now, groups }
    }
}

/// A session marked full send: everything it waits for is answered by itself by full send's
/// rules. An agent may ask for the mark; only the person gives it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct FullSend {
    /// The session.
    pub session: SessionKey,
    /// Who asked for it: the agent, through a wait, or none when the person marked it unasked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requested_by: Option<Requester>,
    /// The login of the person who approved it.
    pub approved_by: String,
    /// Since when, in milliseconds since the epoch.
    pub since: i64,
}

/// Who asked for full send.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Requester {
    /// The session's agent.
    Agent,
}
