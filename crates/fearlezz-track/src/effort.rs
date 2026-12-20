//! Efforts: what sessions work toward. Efforts nest (part of) and link to each other by eight
//! links in five groups; sessions attach to them. Each fact says how it was found: seen by a
//! hook, told by an agent, or set by the person. What is told never closes a wait and never
//! says an effort is proven or landed.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::session::{Need, Session, Standing};
use crate::signal::SessionKey;
use crate::wait::Wait;

/// How a fact was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// Seen: a hook of the agent's tool, or GitHub, showed it.
    Seen,
    /// Told: an agent said so.
    Told,
    /// The person set it on the host.
    Person,
}

/// What it takes for an effort to be done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Done {
    /// Its pull requests merged.
    Landed,
    /// Its proof passed.
    Proven,
    /// A release carries it.
    Released,
    /// The person says so.
    #[default]
    ByHand,
}

impl Done {
    /// The rule an effort starts with, by who named it: one an agent names or a hook saw lands
    /// with its pull requests, so its work closes it; the person's own is done when they say.
    pub fn named_by(by: Source) -> Done {
        match by {
            Source::Seen | Source::Told => Done::Landed,
            Source::Person => Done::ByHand,
        }
    }
}

/// When an effort was done, and how that was found: seen when its pull request merged, or the
/// person said so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Finished {
    /// When, in milliseconds since the epoch.
    pub at: i64,
    /// How it was found.
    pub by: Source,
}

/// One effort.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Effort {
    /// Its id in the person's space.
    pub id: u64,
    /// What it is, in a few words.
    pub title: String,
    /// The effort it is part of, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u64>,
    /// What it takes to be done.
    pub done: Done,
    /// When it was made, in milliseconds since the epoch.
    pub made: i64,
    /// Who made it: the person, or an agent that named it.
    pub by: Source,
    /// When it was done, once it is; open until then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished: Option<Finished>,
}

impl Effort {
    /// Whether its work's pull request merging closes it: it is open and its rule is that its
    /// pull requests merged.
    pub fn closes_on_merge(&self) -> bool {
        self.finished.is_none() && self.done == Done::Landed
    }
}

/// The five groups of links.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum LinkGroup {
    /// Part of.
    Structure,
    /// Came from, replaces.
    Lineage,
    /// Waits on, stacked on.
    Order,
    /// Caused by.
    Cause,
    /// Shares ground with, refers to.
    Context,
}

/// How one effort links to another: `from` is the subject, `to` the object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    /// `from` is part of `to`: its parent. An effort is part of one effort at most.
    PartOf,
    /// `from` came from `to`: `to` needed it.
    CameFrom,
    /// `from` replaces `to`.
    Replaces,
    /// `from` waits on `to`.
    WaitsOn,
    /// `from` is stacked on `to`.
    StackedOn,
    /// `from` is caused by `to`.
    CausedBy,
    /// `from` shares ground with `to`.
    SharesGroundWith,
    /// `from` refers to `to`.
    RefersTo,
}

impl LinkKind {
    /// All eight.
    pub const ALL: [LinkKind; 8] = [
        LinkKind::PartOf,
        LinkKind::CameFrom,
        LinkKind::Replaces,
        LinkKind::WaitsOn,
        LinkKind::StackedOn,
        LinkKind::CausedBy,
        LinkKind::SharesGroundWith,
        LinkKind::RefersTo,
    ];

    /// Its group.
    pub fn group(self) -> LinkGroup {
        match self {
            LinkKind::PartOf => LinkGroup::Structure,
            LinkKind::CameFrom | LinkKind::Replaces => LinkGroup::Lineage,
            LinkKind::WaitsOn | LinkKind::StackedOn => LinkGroup::Order,
            LinkKind::CausedBy => LinkGroup::Cause,
            LinkKind::SharesGroundWith | LinkKind::RefersTo => LinkGroup::Context,
        }
    }
}

/// A link between two efforts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Link {
    /// The subject.
    pub from: u64,
    /// How it links.
    pub link: LinkKind,
    /// The object.
    pub to: u64,
    /// How it was found.
    pub by: Source,
    /// When, in milliseconds since the epoch.
    pub at: i64,
}

/// A session attached to an effort.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Attachment {
    /// The session.
    pub session: SessionKey,
    /// The effort.
    pub effort: u64,
    /// How it was found.
    pub by: Source,
    /// When, in milliseconds since the epoch.
    pub at: i64,
}

/// An effort as a signal names it: by its id, or by its title, which names the person's newest
/// effort of that title or makes one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum EffortRef {
    /// By id.
    Id(u64),
    /// By title.
    Title(String),
}

/// An agent's status: its latest word on what it does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Report {
    /// The session that said it.
    pub session: SessionKey,
    /// When, in milliseconds since the epoch.
    pub at: i64,
    /// What it said.
    pub words: String,
}

/// Where an effort stands, rolled up from its sessions, their open waits and its parts: the
/// most pressing of them, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Rolled {
    /// Something in it waits for the person.
    NeedsYou,
    /// Something in it is at work.
    Working,
    /// Its sessions went quiet.
    Quiet,
    /// Its sessions ended.
    Ended,
    /// No session works on it yet.
    Idle,
}

impl Rolled {
    /// Where one session stands, rolled: asking or its turn ended is the person's.
    pub fn of(standing: Standing) -> Rolled {
        match standing {
            Standing::NeedsYou {
                why: Need::Permission | Need::Input | Need::Turn,
            } => Rolled::NeedsYou,
            Standing::Working => Rolled::Working,
            Standing::Quiet => Rolled::Quiet,
            Standing::Ended => Rolled::Ended,
        }
    }

    /// The most pressing of `all`; idle for none.
    pub fn up(all: impl IntoIterator<Item = Rolled>) -> Rolled {
        all.into_iter().min().unwrap_or(Rolled::Idle)
    }
}

/// A session as an effort shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Member {
    /// The session where it stands now.
    pub session: Session,
    /// How it came to be attached.
    pub by: Source,
}

/// One effort in the tree, with its sessions and its parts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Row {
    /// The effort.
    pub effort: Effort,
    /// Where it stands, rolled up from its sessions, their open waits and its parts.
    pub standing: Rolled,
    /// Its sessions, newest activity first.
    pub sessions: Vec<Member>,
    /// Its parts, the same way.
    pub parts: Vec<Row>,
}

/// Every effort of the person as a tree: the efforts part of none at the top, newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Tree {
    /// When it was read, in milliseconds since the epoch.
    pub now: i64,
    /// The efforts at the top.
    pub efforts: Vec<Row>,
}

/// What the tree is read from: the space's efforts, their part of links, the attachments, the
/// sessions as they stand now and the open waits.
#[derive(Clone, Copy, Debug)]
pub struct Facts<'a> {
    /// Every effort, `parent` set from its part of link.
    pub efforts: &'a [Effort],
    /// Every attachment.
    pub attachments: &'a [Attachment],
    /// The attached sessions where they stand now.
    pub sessions: &'a [Session],
    /// The open waits of those sessions.
    pub waits: &'a [Wait],
}

impl Facts<'_> {
    /// The tree at `now`.
    pub fn tree(&self, now: i64) -> Tree {
        let mut seen = BTreeSet::new();
        let ids: BTreeSet<u64> = self.efforts.iter().map(|e| e.id).collect();
        let mut tops: Vec<&Effort> = self
            .efforts
            .iter()
            .filter(|e| e.parent.is_none_or(|p| !ids.contains(&p)))
            .collect();
        tops.sort_by(|a, b| b.made.cmp(&a.made).then(b.id.cmp(&a.id)));
        Tree {
            now,
            efforts: tops.into_iter().map(|e| self.row(e, &mut seen)).collect(),
        }
    }

    /// The row of `effort`; `seen` keeps a part from showing twice.
    pub fn row(&self, effort: &Effort, seen: &mut BTreeSet<u64>) -> Row {
        seen.insert(effort.id);
        let mut parts: Vec<&Effort> = self
            .efforts
            .iter()
            .filter(|e| e.parent == Some(effort.id) && !seen.contains(&e.id))
            .collect();
        parts.sort_by(|a, b| b.made.cmp(&a.made).then(b.id.cmp(&a.id)));
        let parts: Vec<Row> = parts.into_iter().map(|e| self.row(e, seen)).collect();
        let sessions = self.members(effort.id);
        let asking = sessions.iter().any(|m| {
            self.waits
                .iter()
                .any(|w| w.is_open() && w.session() == Some(&m.session.key))
        });
        let standing = Rolled::up(
            sessions
                .iter()
                .map(|m| Rolled::of(m.session.standing))
                .chain(asking.then_some(Rolled::NeedsYou))
                .chain(parts.iter().map(|p| p.standing)),
        );
        Row {
            effort: effort.clone(),
            standing,
            sessions,
            parts,
        }
    }

    /// The sessions attached to effort `id`, newest activity first.
    fn members(&self, id: u64) -> Vec<Member> {
        let by: BTreeMap<&SessionKey, Source> = self
            .attachments
            .iter()
            .filter(|a| a.effort == id)
            .map(|a| (&a.session, a.by))
            .collect();
        let mut members: Vec<Member> = self
            .sessions
            .iter()
            .filter_map(|s| {
                by.get(&s.key).map(|by| Member {
                    session: s.clone(),
                    by: *by,
                })
            })
            .collect();
        members.sort_by(|a, b| {
            b.session
                .last
                .cmp(&a.session.last)
                .then_with(|| a.session.key.cmp(&b.session.key))
        });
        members
    }
}

/// Something that happened to an effort.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Happened {
    /// A session was attached.
    Attached {
        /// The attachment.
        attachment: Attachment,
    },
    /// A link from or to it was made.
    Linked {
        /// The link.
        link: Link,
    },
    /// A session of it reported.
    Reported {
        /// The report.
        report: Report,
    },
    /// A session of it waited for the person, and how that closed when it did.
    Waited {
        /// The wait.
        wait: Wait,
    },
    /// It was done.
    Finished {
        /// How that was found.
        by: Source,
    },
}

/// One effort in full: its row (its sessions and parts), its links either way and what
/// happened to it, newest first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Detail {
    /// When it was read, in milliseconds since the epoch.
    pub now: i64,
    /// The effort, its sessions and its parts.
    pub row: Row,
    /// Its links, from it and to it.
    pub links: Vec<Link>,
    /// What happened, newest first.
    pub events: Vec<Event>,
}

/// One thing that happened, and when.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Event {
    /// When, in milliseconds since the epoch.
    pub at: i64,
    /// What.
    #[serde(flatten)]
    pub happened: Happened,
}

impl Detail {
    /// Effort `row` in full, from its links, the attachments, its sessions' reports, every
    /// wait of its sessions, open or closed, and when it was done. Facts of other efforts are left out.
    pub fn of(
        now: i64,
        row: Row,
        links: Vec<Link>,
        attachments: &[Attachment],
        reports: &[Report],
        waits: &[Wait],
    ) -> Detail {
        let id = row.effort.id;
        let links: Vec<Link> = links
            .into_iter()
            .filter(|l| l.from == id || l.to == id)
            .collect();
        let attachments: Vec<&Attachment> = attachments.iter().filter(|a| a.effort == id).collect();
        let ours = |key: &SessionKey| attachments.iter().any(|a| &a.session == key);
        let mut events: Vec<Event> = links
            .iter()
            .map(|link| Event {
                at: link.at,
                happened: Happened::Linked { link: link.clone() },
            })
            .chain(attachments.iter().map(|a| Event {
                at: a.at,
                happened: Happened::Attached {
                    attachment: (*a).clone(),
                },
            }))
            .chain(reports.iter().filter(|r| ours(&r.session)).map(|r| Event {
                at: r.at,
                happened: Happened::Reported { report: r.clone() },
            }))
            .chain(
                waits
                    .iter()
                    .filter(|w| w.session().is_some_and(ours))
                    .map(|w| Event {
                        at: w.since,
                        happened: Happened::Waited { wait: w.clone() },
                    }),
            )
            .chain(row.effort.finished.map(|f| Event {
                at: f.at,
                happened: Happened::Finished { by: f.by },
            }))
            .collect();
        events.sort_by_key(|e| std::cmp::Reverse(e.at));
        Detail {
            now,
            row,
            links,
            events,
        }
    }
}
