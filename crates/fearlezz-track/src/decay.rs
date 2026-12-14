//! History decay: how much the space keeps of a fact, by how long ago it closed. An open fact is
//! live and kept whole; for [`RECENT_DAYS`] after it closed everything stays, since Recent draws
//! it; then the effort's page keeps a log of it to a year, an archive to three, and its core
//! facts for good.
//!
//! A fact closes when its effort is done, each part from its own close, so a part done long ago
//! fades while its effort is still open. A session closes with the last effort it works on, or
//! with its last signal when it works on none. Pure, so the space and the tests read the same
//! tiers.

use serde::{Deserialize, Serialize};

use crate::effort::Report;
use crate::recent::{DAY_MS, RECENT_DAYS};
use crate::session::Session;
use crate::signal::{Kind, Place, SessionKey, Signal};

/// How long an effort's page keeps a log of what was said, in days after its close.
pub const LOG_DAYS: u32 = 365;

/// How long an archive of when and where is kept, in days after its close; core facts stay
/// after that.
pub const ARCHIVE_DAYS: u32 = 3 * 365;

/// How much the space keeps of a fact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    /// Open: everything.
    Live,
    /// Closed within [`RECENT_DAYS`]: everything, drawn on Recent.
    Recent,
    /// Closed within [`LOG_DAYS`]: a session's signals rolled into its [`Summary`], with what
    /// it reported.
    Log,
    /// Closed within [`ARCHIVE_DAYS`]: the summary without the words, when and where only.
    Archive,
    /// Older: only the effort, its links and its attachments.
    Core,
}

impl Tier {
    /// The tier at `now` of a fact `closed` then (milliseconds since the epoch), or live while
    /// it is open.
    pub fn of(now: i64, closed: Option<i64>) -> Tier {
        let Some(closed) = closed else {
            return Tier::Live;
        };
        let ago = now - closed;
        if ago < days(RECENT_DAYS) {
            Tier::Recent
        } else if ago < days(LOG_DAYS) {
            Tier::Log
        } else if ago < days(ARCHIVE_DAYS) {
            Tier::Archive
        } else {
            Tier::Core
        }
    }

    /// When a fact `closed` then next moves to an older tier, after `now`; never while it is
    /// open or once it is core.
    pub fn next(now: i64, closed: Option<i64>) -> Option<i64> {
        let closed = closed?;
        [RECENT_DAYS, LOG_DAYS, ARCHIVE_DAYS]
            .into_iter()
            .map(|d| closed + days(d))
            .find(|&at| at > now)
    }
}

/// When a session's facts closed: when the last of the efforts it works on was done (`efforts`,
/// each one's close, none while open), never while one is open, and with its `last` signal when
/// it works on none.
pub fn closed(last: i64, efforts: &[Option<i64>]) -> Option<i64> {
    if efforts.is_empty() {
        return Some(last);
    }
    efforts
        .iter()
        .try_fold(i64::MIN, |latest, closed| closed.map(|at| latest.max(at)))
}

/// A session's signals rolled into one row once they are past Recent: what the effort's log
/// shows of it after its signals are dropped.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Summary {
    /// The session.
    pub session: SessionKey,
    /// Where it last worked.
    pub place: Place,
    /// Its first signal's time, in milliseconds since the epoch.
    pub first: i64,
    /// Its last signal's time.
    pub last: i64,
    /// How many signals it sent.
    pub signals: u64,
    /// Its title, when it had one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What it reported, oldest first; none in the archive.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reports: Vec<Report>,
}

impl Summary {
    /// The summary of one session's `signals`, none when there are none.
    pub fn of(signals: &[Signal]) -> Option<Summary> {
        let first = signals.iter().map(|s| s.at).min()?;
        let last = signals.iter().map(|s| s.at).max()?;
        let session = Session::derive(signals, last)?;
        let mut reports: Vec<Report> = signals
            .iter()
            .filter_map(|s| {
                let Kind::Reported { words } = &s.kind else {
                    return None;
                };
                Some(Report {
                    session: s.session.clone(),
                    at: s.at,
                    words: words.clone(),
                })
            })
            .collect();
        reports.sort_by_key(|r| r.at);
        Some(Summary {
            session: session.key,
            place: session.place,
            first,
            last,
            signals: u64::try_from(signals.len()).unwrap_or(u64::MAX),
            title: session.title,
            reports,
        })
    }

    /// The summary as the archive keeps it: when and where, without the words.
    pub fn archived(self) -> Summary {
        Summary {
            title: None,
            reports: Vec::new(),
            ..self
        }
    }
}

/// `n` days in milliseconds.
fn days(n: u32) -> i64 {
    i64::from(n) * DAY_MS
}
