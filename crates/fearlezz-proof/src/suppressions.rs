//! What a change newly tells a linter not to say: each comment or attribute that silences a
//! rule and was not there on the base commit.

use serde::{Deserialize, Serialize};

/// At most this many of those that need no warning are said one by one.
const SHOWN: usize = 10;

/// One rule a new comment or attribute silences, or every rule at once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Suppression {
    /// The file, from the repository's root.
    pub file: String,
    /// The line it is on.
    pub line: u32,
    /// The rule as it is written there; none when it names no rule and so silences every one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub rule: Option<String>,
    /// How much it silences.
    pub silences: Silences,
}

/// How much a suppression silences.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Silences {
    /// A rule whose findings block.
    Blocking,
    /// Every rule, or a whole group of them.
    Every,
    /// A rule that does not block, or whose level the project's config does not say.
    Other,
}

impl Suppression {
    /// Whether a person should hear of it: it may hide what would have blocked. A written
    /// reason changes nothing here, since the one who silences it also writes the reason.
    #[must_use]
    pub fn warns(&self) -> bool {
        self.silences != Silences::Other
    }

    /// What it silences and where.
    #[must_use]
    pub fn said(&self) -> String {
        let what = self
            .rule
            .as_ref()
            .map_or_else(|| "every rule".into(), |rule| format!("`{rule}`"));
        format!("{what} at {}:{}", self.file, self.line)
    }

    /// Those of `all` that need no warning, a line each, the first few.
    #[must_use]
    pub fn lines(all: &[Suppression]) -> Vec<String> {
        let quiet: Vec<&Suppression> = all.iter().filter(|s| !s.warns()).collect();
        let mut lines: Vec<String> = quiet
            .iter()
            .take(SHOWN)
            .map(|s| format!("new lint suppression, no rule that blocks: {}", s.said()))
            .collect();
        if let Some(more) = quiet.len().checked_sub(SHOWN).filter(|n| *n > 0) {
            lines.push(format!(
                "{} of rules that do not block; proof.json names each",
                crate::plural(more as u64, "more new lint suppression")
            ));
        }
        lines
    }
}
