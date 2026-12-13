//! A wait: something a session or a work needs from the person, until it is answered or what it
//! asked moves on. The person's inbox is every open wait, by kind, oldest first.
//!
//! A session asks through its agent's tool: a question, a permission, a request for full send.
//! A work the host proves (a pull request) asks too: a look at its pictures, an accept of a
//! weaker proof, a merge, or something by hand when its review is stuck. Those come from the
//! work, never from an agent.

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
    /// A pull request ready to merge: its proof passed, its pictures were looked at and GitHub
    /// says it merges.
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
    /// The work it asked about no longer asks it, with no answer of the person's: it was
    /// merged or closed, pushed again, looked at on its page, or settled by itself.
    Settled {
        /// When, in milliseconds since the epoch.
        at: i64,
    },
}

/// An answer taken that waits for GitHub: a yes to a merge, an accept or a look, which closes
/// the wait once GitHub shows it carried out (the merge confirmed, the accept or the looks in
/// the review).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Taken {
    /// The answer.
    #[serde(flatten)]
    pub answer: Answer,
    /// Who answered.
    #[serde(flatten)]
    pub who: Who,
    /// Where.
    #[serde(rename = "where")]
    pub place: Where,
    /// When, in milliseconds since the epoch.
    pub at: i64,
}

/// Who asks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum Asker {
    /// An agent session, through its tool.
    Session {
        /// The session.
        session: SessionKey,
        /// The place in the session of the signal that asked.
        n: u64,
    },
    /// A work the host proves: a pull request.
    Work {
        /// The work.
        work: WorkAsk,
    },
}

/// The work a wait asks about, as it stood when it asked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct WorkAsk {
    /// The work's id on the host.
    pub work: String,
    /// Its GitHub repository, `owner/name`.
    pub repository: String,
    /// Its branch.
    pub branch: String,
    /// Its pull request.
    pub pull: u64,
    /// The pull request's title.
    pub title: String,
    /// The head the ask is about: a merge merges exactly this commit.
    pub head: String,
    /// The work's page on the host.
    pub path: String,
}

/// One wait.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Wait {
    /// Its id in the person's space.
    pub id: u64,
    /// Who asks: a session, or a work, its fields beside the wait's own.
    #[serde(flatten)]
    pub from: Asker,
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
    /// The answer taken while it waits for GitHub to carry it out; it stays open until then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken: Option<Taken>,
    /// Why GitHub last refused to carry out an answer, in plain words; the wait stays open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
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
    /// The wait was answered first and waits for GitHub to carry the answer out.
    Taken,
    /// The wait changed since the version the answer names.
    Stale,
    /// The answer does not fit how the wait is answered.
    Unfit,
}

impl Wait {
    /// A wait a session's signal `n` opened, at version 1.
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
            from: Asker::Session { session, n },
            kind,
            ask,
            last_message,
            since,
            closes: kind.closes(),
            taken: None,
            refused: None,
            closed: None,
            version: 1,
        }
    }

    /// A wait `work` opened, at version 1.
    pub fn of_work(id: u64, work: WorkAsk, kind: WaitKind, ask: Question, since: i64) -> Wait {
        Wait {
            id,
            from: Asker::Work { work },
            kind,
            ask,
            last_message: None,
            since,
            closes: kind.closes(),
            taken: None,
            refused: None,
            closed: None,
            version: 1,
        }
    }

    /// The session that waits, when a session asked.
    pub fn session(&self) -> Option<&SessionKey> {
        match &self.from {
            Asker::Session { session, .. } => Some(session),
            Asker::Work { .. } => None,
        }
    }

    /// The place in its session of the signal that opened it, when a session asked.
    pub fn n(&self) -> Option<u64> {
        match &self.from {
            Asker::Session { n, .. } => Some(*n),
            Asker::Work { .. } => None,
        }
    }

    /// The work that asks, when a work asked.
    pub fn work(&self) -> Option<&WorkAsk> {
        match &self.from {
            Asker::Work { work } => Some(work),
            Asker::Session { .. } => None,
        }
    }

    /// Whether it still waits.
    pub fn is_open(&self) -> bool {
        self.closed.is_none()
    }

    /// Whether `answer` waits for GitHub before it closes the wait: a yes to a work's merge,
    /// accept or look, which the host carries out and GitHub then shows.
    pub fn waits_for_github(&self, answer: &Answer) -> bool {
        self.work().is_some()
            && *answer == Answer::Yes
            && matches!(
                self.kind,
                WaitKind::Merge | WaitKind::Accept | WaitKind::Look
            )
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

    /// Takes `answer` for the wait at `version`: the first answer wins. It closes the wait,
    /// unless it waits for GitHub (`waits_for_github`): then it is taken, and the wait closes
    /// once GitHub shows it carried out (`confirm`), or opens again if GitHub refuses (`refuse`).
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
        if self.taken.is_some() {
            return Err(Refused::Taken);
        }
        if version != self.version {
            return Err(Refused::Stale);
        }
        if !self.fits(&answer) {
            return Err(Refused::Unfit);
        }
        if self.waits_for_github(&answer) {
            self.taken = Some(Taken {
                answer,
                who,
                place,
                at,
            });
            self.refused = None;
        } else {
            self.closed = Some(Closed::Answered {
                answer,
                who,
                place,
                at,
            });
        }
        self.version += 1;
        Ok(())
    }

    /// GitHub refused to carry out the answer taken, for `why` in plain words: the wait waits
    /// for the person again, saying why. Whether it changed.
    pub fn refuse(&mut self, why: &str) -> bool {
        if !self.is_open() || (self.taken.is_none() && self.refused.as_deref() == Some(why)) {
            return false;
        }
        self.taken = None;
        self.refused = Some(why.to_owned());
        self.version += 1;
        true
    }

    /// What the work asked no longer needs anyone. When the answer taken was `carried` out it
    /// closes as answered then; otherwise it settled without one, also when an answer taken was
    /// never carried out (the work moved on first). Whether it changed.
    pub fn settle(&mut self, carried: bool, at: i64) -> bool {
        if !self.is_open() {
            return false;
        }
        self.closed = Some(match self.taken.take().filter(|_| carried) {
            Some(Taken {
                answer,
                who,
                place,
                at,
            }) => Closed::Answered {
                answer,
                who,
                place,
                at,
            },
            None => Closed::Settled { at },
        });
        self.version += 1;
        true
    }

    /// Whether a person or full send answered it, as against it settling or moving on.
    pub fn was_answered(&self) -> bool {
        matches!(self.closed, Some(Closed::Answered { .. }))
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
    /// can do: a question with no recommended option, something by hand, or an answer GitHub
    /// refused, which full send would only send again.
    pub fn by_full_send(&self) -> Option<(Answer, Rule)> {
        if self.refused.is_some() || self.taken.is_some() {
            return None;
        }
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
