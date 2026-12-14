//! What the Fearlezz companion says about agent sessions, and what the person's space on the
//! proof host derives from it: where each session stands, what waits for the person, and the
//! efforts the sessions work toward.
//!
//! The companion, installed once per machine apart from the proving CLI, turns the hooks of
//! agent tools (Claude Code, Codex, and others) into [`Signal`]s, keeps them in a local journal
//! and sends them to the person's own space on the proof host in a [`Batch`]. The host keeps
//! them and derives each [`Session`] from them with [`Session::derive`], opens a [`Wait`] for
//! each ask (and for what a work the host proves asks of the person, [`WorkAsk`]), and shows
//! the waits as the person's [`Inbox`] and the [`Effort`]s as a [`Tree`], and what happened to
//! them lately as [`Recent`] lines; how much it keeps of each, by how long ago it closed, is its
//! [`Tier`].
//!
//! These types are the allow list of what may leave a machine. A signal says which agent and
//! session, when, what kind of moment it was, and where (a GitHub repository, a branch and a
//! folder's name). The only text of the agent's own a signal carries is this, each as the agent
//! or its tool put it:
//!
//! - an ask: the question, or what a permission prompt shows the person (which names the tool
//!   call it asks to allow, such as its command), its options and the one the agent recommends
//!   ([`Question`]), and the answer the tool saw ([`Answer`]);
//! - the agent's last chat message before it asked, and the last of its turn when it stops (its
//!   last word while idle): the one exception to sending no transcript;
//! - the agent's status reports ([`Report`]);
//! - the session's title, kept only in the person's own space;
//! - the titles of efforts it names and the links between them ([`EffortRef`], [`LinkKind`]),
//!   and why it asks for full send.
//!
//! The space tells the companion back only what the person said there ([`Down`]): answers to
//! asks, full send marks and requests for status.
//!
//! Nothing else: never a prompt, code, any other part of a transcript, a tool's input beyond
//! what a permission prompt shows, or a path. Only serde, so the proof host builds it to wasm.

mod channel;
mod decay;
mod effort;
mod recent;
mod session;
mod signal;
mod wait;

pub use channel::{Delivered, Down, StatusAnswer, StatusAsk};
pub use decay::{ARCHIVE_DAYS, LOG_DAYS, Summary, Tier, closed};
pub use effort::{
    Attachment, Detail, Done, Effort, EffortRef, Event, Facts, Finished, Happened, Link, LinkGroup,
    LinkKind, Member, Report, Rolled, Row, Source, Tree,
};
pub use recent::{
    DAY_MS, Line, RECENT_DAYS, Recent, RecentFacts, Station, StationKind, WEEK_DAYS, WorkFacts,
};
pub use session::{Need, QUIET_MS, Session, Standing, TURN_MS};
pub use signal::{Accepted, Agent, Ask, Batch, Kind, Place, SessionKey, Signal};
pub use wait::{
    Answer, Asker, Choice, Closed, Closes, FullSend, Group, Inbox, Question, Refused, Requester,
    Rule, Taken, Wait, WaitKind, Where, Who, WorkAsk,
};
