//! Recent: what happened to the person's efforts over the last days, drawn as lines that branch
//! and join. Each effort is a line from when it started (or the window's start) to when it was
//! done, or on past now while it is open; a part branches off its effort's line when it starts
//! and joins it again once it is done. Stations on a line are the moments worth seeing: it
//! started, a pull request opened, its proof passed, it needed the person, its pull request
//! merged, it was done, and it is at work now.
//!
//! Read from the space's facts and what the host's database knows of the works its sessions
//! are on ([`WorkFacts`]); pure, so the page and the tests read the same lines.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::effort::{Attachment, Effort};
use crate::session::{Session, Standing};
use crate::wait::Wait;

/// A day, in milliseconds.
pub const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// How far back Recent reaches, in days: older than this an effort's page keeps its log.
pub const RECENT_DAYS: u32 = 30;

/// The days the "this week" box spans.
pub const WEEK_DAYS: u32 = 7;

/// What the host knows of one work a session is on, read from its database: when its pull
/// request opened, when each of its proof runs passed, and when its pull request merged.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct WorkFacts {
    /// Its GitHub repository, `owner/name`, in any case.
    pub repository: String,
    /// Its branch.
    pub branch: String,
    /// Its pull request's number, when it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<u64>,
    /// When its pull request was first seen open, in milliseconds since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opened: Option<i64>,
    /// When each run of its proof that passed ended, in milliseconds since the epoch.
    #[serde(default)]
    pub passed: Vec<i64>,
    /// When its pull request merged, in milliseconds since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged: Option<i64>,
}

/// What a station marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StationKind {
    /// The effort started.
    Started,
    /// A pull request of its work opened.
    PullOpened,
    /// Its work's proof passed (the last pass of a day).
    Proved,
    /// It waited for the person.
    NeedsYou,
    /// A pull request of its work merged.
    Merged,
    /// It was done.
    Landed,
    /// It is at work now.
    Working,
}

/// One station on a line.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Station {
    /// When, in milliseconds since the epoch.
    pub at: i64,
    /// What it marks.
    pub kind: StationKind,
    /// What it was, in a few words: the ask that waited, the pull request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    /// Whether it still waits: an ask nobody answered yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
}

/// One effort's line, with its parts' lines branching off it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Line {
    /// The effort.
    pub effort: u64,
    /// Its title.
    pub title: String,
    /// Where the line starts: when the effort started (its first fact, which may come before it
    /// was named), or the window's start when that was before it.
    pub from: i64,
    /// Whether it started inside the window, so a part's line branches off its effort's there.
    pub began: bool,
    /// When it was done, where the line ends (and a part's joins its effort's); none while it
    /// is open, and its line goes on past now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<i64>,
    /// Its stations, oldest first.
    pub stations: Vec<Station>,
    /// Its parts, by when they started.
    pub parts: Vec<Line>,
}

/// The person's recent efforts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Recent {
    /// When it was read, in milliseconds since the epoch.
    pub now: i64,
    /// How many days it reaches back.
    pub days: u32,
    /// Where the window starts: `days` before now.
    pub from: i64,
    /// Where this week starts: `WEEK_DAYS` before now, or the window's start if later.
    pub week: i64,
    /// The efforts part of none shown, by when they started; each with its parts.
    pub lines: Vec<Line>,
}

/// What Recent is read from: the space's efforts (`parent` set), attachments, the attached
/// sessions where they stand now, their waits open or closed with the works' waits, and the
/// works those sessions are on.
#[derive(Clone, Copy, Debug)]
pub struct RecentFacts<'a> {
    /// Every effort.
    pub efforts: &'a [Effort],
    /// Every attachment.
    pub attachments: &'a [Attachment],
    /// The attached sessions where they stand now.
    pub sessions: &'a [Session],
    /// The waits of those sessions and of the works they are on, open or closed.
    pub waits: &'a [Wait],
    /// The works those sessions are on.
    pub works: &'a [WorkFacts],
}

impl RecentFacts<'_> {
    /// The last `days` (1 to `RECENT_DAYS`) before `now`. An effort shows when it started or
    /// was done in that window, or something on its line happened there; a part shows under its
    /// effort when that shows, else on its own.
    pub fn recent(&self, now: i64, days: u32) -> Recent {
        let days = days.clamp(1, RECENT_DAYS);
        let from = now - i64::from(days) * DAY_MS;
        let week = (now - i64::from(WEEK_DAYS) * DAY_MS).max(from);
        let mut lines: BTreeMap<u64, Line> = self
            .efforts
            .iter()
            .filter(|e| e.made <= now)
            .filter_map(|e| {
                let line = self.line(e, now, from);
                let shown = line.began
                    || e.finished.is_some_and(|f| f.at >= from)
                    || !line.stations.is_empty();
                shown.then_some((e.id, line))
            })
            .collect();
        // Parts move under their effort, deepest first, so a part of a part lands whole.
        let parents: BTreeMap<u64, u64> = self
            .efforts
            .iter()
            .filter_map(|e| Some((e.id, e.parent?)))
            .collect();
        let depth = |mut id: u64| {
            let mut seen = BTreeSet::new();
            while let Some(up) = parents.get(&id) {
                if !seen.insert(id) {
                    break;
                }
                id = *up;
            }
            seen.len()
        };
        let mut ids: Vec<u64> = lines.keys().copied().collect();
        ids.sort_by_key(|id| std::cmp::Reverse(depth(*id)));
        for id in ids {
            let Some(parent) = parents.get(&id) else {
                continue;
            };
            if !lines.contains_key(parent) {
                continue;
            }
            if let Some(part) = lines.remove(&id)
                && let Some(up) = lines.get_mut(parent)
            {
                up.parts.push(part);
            }
        }
        let mut lines: Vec<Line> = lines.into_values().collect();
        order(&mut lines);
        Recent {
            now,
            days,
            from,
            week,
            lines,
        }
    }

    /// Effort `effort`'s own line (no parts yet) in the window from `from` to `now`.
    fn line(&self, effort: &Effort, now: i64, from: i64) -> Line {
        let keys: BTreeSet<_> = self
            .attachments
            .iter()
            .filter(|a| a.effort == effort.id)
            .map(|a| &a.session)
            .collect();
        let sessions: Vec<&Session> = self
            .sessions
            .iter()
            .filter(|s| keys.contains(&s.key))
            .collect();
        let places: BTreeSet<(String, String)> = sessions
            .iter()
            .filter_map(|s| {
                Some((
                    s.place.repository.as_ref()?.to_lowercase(),
                    s.place.branch.clone()?,
                ))
            })
            .collect();
        let works: Vec<&WorkFacts> = self
            .works
            .iter()
            .filter(|w| places.contains(&(w.repository.to_lowercase(), w.branch.clone())))
            .collect();
        let mut stations = Vec::new();
        for work in &works {
            let pull = work.pull.map(|n| format!("pull {n}"));
            if let Some(at) = work.opened {
                stations.push(station(at, StationKind::PullOpened, pull.clone()));
            }
            // The last pass of each day (in UTC): a day of pushes is one station.
            let mut days: BTreeMap<i64, i64> = BTreeMap::new();
            for at in &work.passed {
                let day = at.div_euclid(DAY_MS);
                let last = days.entry(day).or_insert(*at);
                *last = (*last).max(*at);
            }
            stations.extend(
                days.into_values()
                    .map(|at| station(at, StationKind::Proved, None)),
            );
            if let Some(at) = work.merged
                && effort.finished.is_none_or(|f| f.at != at)
            {
                stations.push(station(at, StationKind::Merged, pull));
            }
        }
        for wait in self.waits {
            let ours = wait.session().is_some_and(|s| keys.contains(s))
                || wait.work().is_some_and(|w| {
                    places.contains(&(w.repository.to_lowercase(), w.branch.clone()))
                });
            if ours {
                stations.push(Station {
                    at: wait.since,
                    kind: StationKind::NeedsYou,
                    words: Some(wait.ask.words.clone()).filter(|w| !w.is_empty()),
                    open: wait.is_open(),
                });
            }
        }
        if let Some(done) = effort.finished {
            stations.push(station(done.at, StationKind::Landed, None));
        }
        if effort.finished.is_none() && sessions.iter().any(|s| s.standing == Standing::Working) {
            stations.push(station(now, StationKind::Working, None));
        }
        // It started with its first fact: a session may have asked before the effort was named.
        let start = stations
            .iter()
            .map(|s| s.at)
            .chain([effort.made])
            .min()
            .unwrap_or(effort.made);
        stations.push(station(start, StationKind::Started, None));
        stations.retain(|s| s.at >= from && s.at <= now);
        stations.sort_by(|a, b| a.at.cmp(&b.at).then(a.kind.cmp(&b.kind)));
        Line {
            effort: effort.id,
            title: effort.title.clone(),
            from: start.max(from),
            began: start >= from,
            to: effort.finished.map(|f| f.at),
            stations,
            parts: Vec::new(),
        }
    }
}

fn station(at: i64, kind: StationKind, words: Option<String>) -> Station {
    Station {
        at,
        kind,
        words,
        open: false,
    }
}

/// Orders `lines` and their parts by where they start.
fn order(lines: &mut [Line]) {
    lines.sort_by(|a, b| a.from.cmp(&b.from).then(a.effort.cmp(&b.effort)));
    for line in lines {
        order(&mut line.parts);
    }
}
