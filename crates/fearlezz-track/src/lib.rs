//! What the Fearlezz companion says about agent sessions, and where each session stands.
//!
//! The companion, installed once per machine apart from the proving CLI, turns the hooks of
//! agent tools (Claude Code, Codex, and others) into [`Signal`]s, keeps them in a local journal
//! and sends them to the person's own space on the proof host in a [`Batch`]. The host keeps
//! them and derives each [`Session`] from them with [`Session::derive`], which the board page
//! shows.
//!
//! These types are the allow list of what may leave a machine: a signal says which agent and
//! session, when, what kind of moment it was, and where (a GitHub repository, a branch and a
//! folder's name). It never carries a prompt, code, a transcript, a tool's input or a path.
//! Only serde, so the proof host builds it to wasm.

mod session;
mod signal;

pub use session::{Need, QUIET_MS, Session, Standing, TURN_MS};
pub use signal::{Accepted, Agent, Ask, Batch, Kind, Place, SessionKey, Signal};
