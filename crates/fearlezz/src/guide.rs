//! What `fearlezz setup guide` prints: the guide that sets a project up, and the topics the agent
//! skill names but leaves out, so an agent reads one when it touches that part. All are embedded
//! like the skill, so they match the installed version and need no network.

use clap::ValueEnum;

/// The guide an agent follows to set Fearlezz up in a repository.
pub(crate) const SETUP: &str = include_str!("../../../skills/fearlezz/GUIDE.md");

/// One part of Fearlezz, named by the word the skill's table uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Topic {
    Ask,
    Status,
    Checks,
    Tests,
    RedBeforeGreen,
    Coverage,
    Findings,
    Rules,
    Pictures,
    Recording,
    Texts,
    Review,
    Pieces,
    Env,
    Queue,
    Base,
    Ci,
    Release,
}

impl Topic {
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::Ask => include_str!("../../../skills/fearlezz/topics/ask.md"),
            Self::Status => include_str!("../../../skills/fearlezz/topics/status.md"),
            Self::Checks => include_str!("../../../skills/fearlezz/topics/checks.md"),
            Self::Tests => include_str!("../../../skills/fearlezz/topics/tests.md"),
            Self::RedBeforeGreen => {
                include_str!("../../../skills/fearlezz/topics/red-before-green.md")
            }
            Self::Coverage => include_str!("../../../skills/fearlezz/topics/coverage.md"),
            Self::Findings => include_str!("../../../skills/fearlezz/topics/findings.md"),
            Self::Rules => include_str!("../../../skills/fearlezz/topics/rules.md"),
            Self::Pictures => include_str!("../../../skills/fearlezz/topics/pictures.md"),
            Self::Recording => include_str!("../../../skills/fearlezz/topics/recording.md"),
            Self::Texts => include_str!("../../../skills/fearlezz/topics/texts.md"),
            Self::Review => include_str!("../../../skills/fearlezz/topics/review.md"),
            Self::Pieces => include_str!("../../../skills/fearlezz/topics/pieces.md"),
            Self::Env => include_str!("../../../skills/fearlezz/topics/env.md"),
            Self::Queue => include_str!("../../../skills/fearlezz/topics/queue.md"),
            Self::Base => include_str!("../../../skills/fearlezz/topics/base.md"),
            Self::Ci => include_str!("../../../skills/fearlezz/topics/ci.md"),
            Self::Release => include_str!("../../../skills/fearlezz/topics/release.md"),
        }
    }
}
