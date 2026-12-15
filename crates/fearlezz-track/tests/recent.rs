//! Recent: efforts as lines that branch and join, with stations for what happened on them.

use fearlezz_track::{
    Agent, Attachment, DAY_MS, Done, Effort, Finished, Kind, Line, Place, Question, Recent,
    RecentFacts, Session, SessionKey, Signal, Source, StationKind, Wait, WaitKind, WorkAsk,
    WorkFacts,
};

const NOW: i64 = 1_800_000_000_000;
const HOUR: i64 = 60 * 60 * 1000;

fn key(id: &str) -> SessionKey {
    SessionKey {
        agent: Agent::ClaudeCode,
        id: id.to_owned(),
    }
}

/// A session `id` on `branch` of `Owner/Repo`, signalling `kinds` from `at` on, read at `NOW`.
fn session(id: &str, branch: &str, at: i64, kinds: Vec<Kind>) -> Session {
    let place = Place {
        repository: Some("Owner/Repo".to_owned()),
        branch: Some(branch.to_owned()),
        folder: None,
    };
    let signals: Vec<Signal> = kinds
        .into_iter()
        .enumerate()
        .map(|(i, kind)| Signal {
            session: key(id),
            n: i as u64 + 1,
            at: at + i as i64,
            kind,
            place: Some(place.clone()),
            parent: None,
        })
        .collect();
    Session::derive(&signals, NOW).unwrap()
}

fn effort(id: u64, parent: Option<u64>, made: i64, finished: Option<i64>) -> Effort {
    Effort {
        id,
        title: format!("effort {id}"),
        parent,
        done: Done::Landed,
        made,
        by: Source::Told,
        finished: finished.map(|at| Finished {
            at,
            by: Source::Seen,
        }),
    }
}

fn attach(session: &str, effort: u64) -> Attachment {
    Attachment {
        session: key(session),
        effort,
        by: Source::Told,
        at: NOW - 10 * DAY_MS,
    }
}

fn kinds(line: &Line) -> Vec<StationKind> {
    line.stations.iter().map(|s| s.kind).collect()
}

fn read(
    efforts: &[Effort],
    attachments: &[Attachment],
    sessions: &[Session],
    waits: &[Wait],
    works: &[WorkFacts],
    days: u32,
) -> Recent {
    RecentFacts {
        efforts,
        attachments,
        sessions,
        waits,
        works,
    }
    .recent(NOW, days)
}

#[test]
fn a_part_branches_off_its_effort_and_joins_it_once_done() {
    let efforts = [
        effort(1, None, NOW - 20 * DAY_MS, None),
        effort(2, Some(1), NOW - 10 * DAY_MS, Some(NOW - 4 * DAY_MS)),
        effort(3, Some(1), NOW - 2 * DAY_MS, None),
    ];
    let recent = read(&efforts, &[], &[], &[], &[], 30);
    assert_eq!(recent.from, NOW - 30 * DAY_MS);
    assert_eq!(recent.week, NOW - 7 * DAY_MS, "this week's box");
    let [top] = &*recent.lines else {
        panic!("one effort at the top: {recent:#?}")
    };
    assert_eq!(top.effort, 1);
    assert!(top.began, "it started in the window");
    assert_eq!(top.to, None, "open: its line goes on past now");
    let parts: Vec<(u64, i64, Option<i64>)> =
        top.parts.iter().map(|p| (p.effort, p.from, p.to)).collect();
    assert_eq!(
        parts,
        [
            (2, NOW - 10 * DAY_MS, Some(NOW - 4 * DAY_MS)),
            (3, NOW - 2 * DAY_MS, None)
        ],
        "each part branches where it started and joins where it was done, oldest first"
    );
    assert_eq!(
        kinds(&top.parts[0]),
        [StationKind::Started, StationKind::Landed]
    );
}

#[test]
fn the_window_keeps_what_happened_in_it() {
    let efforts = [
        // Done before the window: gone.
        effort(1, None, NOW - 60 * DAY_MS, Some(NOW - 40 * DAY_MS)),
        // Open since long ago with nothing new: gone.
        effort(2, None, NOW - 60 * DAY_MS, None),
        // Open since long ago, done this week: shown from the window's start.
        effort(3, None, NOW - 60 * DAY_MS, Some(NOW - 2 * DAY_MS)),
        // Started ten days ago: in 30 days, not in 7.
        effort(4, None, NOW - 10 * DAY_MS, Some(NOW - 9 * DAY_MS)),
    ];
    let month = read(&efforts, &[], &[], &[], &[], 30);
    let shown: Vec<(u64, i64, bool)> = month
        .lines
        .iter()
        .map(|l| (l.effort, l.from, l.began))
        .collect();
    assert_eq!(
        shown,
        [(3, NOW - 30 * DAY_MS, false), (4, NOW - 10 * DAY_MS, true)]
    );
    assert_eq!(
        kinds(&month.lines[0]),
        [StationKind::Landed],
        "its start is outside the window"
    );
    let week = read(&efforts, &[], &[], &[], &[], 7);
    assert_eq!(week.week, week.from, "the week is the whole window");
    let shown: Vec<u64> = week.lines.iter().map(|l| l.effort).collect();
    assert_eq!(shown, [3]);
    assert_eq!(
        read(&efforts, &[], &[], &[], &[], 90).days,
        30,
        "at most 30 days"
    );
}

#[test]
fn a_works_pull_proof_and_merge_are_stations_on_its_efforts_line() {
    let made = NOW - 6 * DAY_MS;
    let efforts = [effort(1, None, made, Some(NOW - DAY_MS))];
    let sessions = [session(
        "s",
        "feat/x",
        made,
        vec![Kind::Started, Kind::Prompted, Kind::Working],
    )];
    let works = [WorkFacts {
        repository: "owner/repo".to_owned(),
        branch: "feat/x".to_owned(),
        pull: Some(7),
        opened: Some(NOW - 5 * DAY_MS),
        // Three passes on one day are one station; one more the next day.
        passed: vec![
            NOW - 3 * DAY_MS,
            NOW - 3 * DAY_MS + HOUR,
            NOW - 3 * DAY_MS + 2 * HOUR,
            NOW - 2 * DAY_MS,
        ],
        // It merged as the effort was done: the station says done.
        merged: Some(NOW - DAY_MS),
    }];
    let other = WorkFacts {
        branch: "feat/other".to_owned(),
        merged: Some(NOW - 3 * DAY_MS),
        ..works[0].clone()
    };
    let recent = read(
        &efforts,
        &[attach("s", 1)],
        &sessions,
        &[],
        &[works[0].clone(), other],
        30,
    );
    let line = &recent.lines[0];
    assert_eq!(
        kinds(line),
        [
            StationKind::Started,
            StationKind::PullOpened,
            StationKind::Proved,
            StationKind::Proved,
            StationKind::Landed,
        ],
        "{line:#?}"
    );
    assert_eq!(line.stations[1].words.as_deref(), Some("pull 7"));
    assert_eq!(
        line.stations[2].at,
        NOW - 3 * DAY_MS + 2 * HOUR,
        "the day's last pass"
    );
    assert!(
        line.stations.iter().all(|s| !s.open),
        "nothing waits: {line:#?}"
    );
}

#[test]
fn asks_are_stations_and_a_working_session_is_one_now() {
    let made = NOW - 3 * DAY_MS;
    let efforts = [effort(1, None, made, None), effort(2, None, made, None)];
    let sessions = [
        session(
            "w",
            "feat/w",
            NOW - HOUR / 60,
            vec![Kind::Started, Kind::Prompted],
        ),
        session("x", "feat/x", made, vec![Kind::Started]),
    ];
    let mut asked = Wait::open(
        1,
        key("w"),
        2,
        WaitKind::Permission,
        Question {
            words: "Run the tests?".to_owned(),
            ..Question::default()
        },
        None,
        NOW - DAY_MS,
    );
    asked.version = 1;
    let merge = Wait::of_work(
        2,
        WorkAsk {
            work: "w1".to_owned(),
            repository: "owner/repo".to_owned(),
            branch: "feat/x".to_owned(),
            pull: 8,
            title: "X".to_owned(),
            head: "abc".to_owned(),
            path: "/owner/repo/pull/8".to_owned(),
        },
        WaitKind::Merge,
        Question {
            words: "Merge X?".to_owned(),
            ..Question::default()
        },
        NOW - 2 * HOUR,
    );
    let recent = read(
        &efforts,
        &[attach("w", 1), attach("x", 2)],
        &sessions,
        &[asked, merge],
        &[],
        7,
    );
    let one = recent.lines.iter().find(|l| l.effort == 1).unwrap();
    assert_eq!(
        kinds(one),
        [
            StationKind::Started,
            StationKind::NeedsYou,
            StationKind::Working
        ],
        "{one:#?}"
    );
    assert_eq!(one.stations[1].words.as_deref(), Some("Run the tests?"));
    assert!(one.stations[1].open, "nobody answered it yet");
    assert_eq!(one.stations[2].at, NOW, "at work now");
    let two = recent.lines.iter().find(|l| l.effort == 2).unwrap();
    assert_eq!(
        kinds(two),
        [StationKind::Started, StationKind::NeedsYou],
        "a work's ask on its branch: {two:#?}"
    );
}

#[test]
fn recent_reads_as_json_the_page_takes() {
    let efforts = [effort(1, None, NOW - DAY_MS, None)];
    let recent = read(&efforts, &[], &[], &[], &[], 7);
    let json = serde_json::to_value(&recent).unwrap();
    assert_eq!(json["days"], 7);
    assert_eq!(json["lines"][0]["stations"][0]["kind"], "started");
    assert!(
        json["lines"][0].get("to").is_none(),
        "an open line has no end"
    );
}

#[test]
fn a_line_starts_at_its_first_fact_when_that_came_before_the_effort() {
    let efforts = [effort(1, None, NOW - DAY_MS, None)];
    let sessions = [session(
        "early",
        "feat/e",
        NOW - 3 * DAY_MS,
        vec![Kind::Started],
    )];
    let early = Wait::open(
        1,
        key("early"),
        1,
        WaitKind::Permission,
        Question::default(),
        None,
        NOW - 2 * DAY_MS,
    );
    let recent = read(&efforts, &[attach("early", 1)], &sessions, &[early], &[], 7);
    let line = &recent.lines[0];
    assert_eq!(
        line.from,
        NOW - 2 * DAY_MS,
        "its session asked before the effort was made"
    );
    assert_eq!(kinds(line), [StationKind::Started, StationKind::NeedsYou]);
    assert_eq!(line.stations[0].at, NOW - 2 * DAY_MS);
}
