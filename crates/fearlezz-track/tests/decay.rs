//! History decay: how much the space keeps of a fact, by how long ago it closed.

use fearlezz_track::{
    ARCHIVE_DAYS, Agent, DAY_MS, Kind, LOG_DAYS, Place, RECENT_DAYS, Report, SessionKey, Signal,
    Summary, Tier, closed,
};

const NOW: i64 = 1_800_000_000_000;

fn days(n: u32) -> i64 {
    i64::from(n) * DAY_MS
}

fn key(id: &str) -> SessionKey {
    SessionKey {
        agent: Agent::ClaudeCode,
        id: id.to_owned(),
    }
}

fn place(branch: &str) -> Place {
    Place {
        repository: Some("Owner/Repo".to_owned()),
        branch: Some(branch.to_owned()),
        folder: None,
    }
}

fn signal(n: u64, at: i64, kind: Kind) -> Signal {
    Signal {
        session: key("s1"),
        n,
        at,
        kind,
        place: Some(place("feat/a")),
        parent: None,
    }
}

#[test]
fn an_open_fact_is_live_and_a_closed_one_steps_down_by_its_age() {
    assert_eq!(Tier::of(NOW, None), Tier::Live);
    assert_eq!(Tier::of(NOW, Some(NOW)), Tier::Recent);
    assert_eq!(
        Tier::of(NOW, Some(NOW - days(RECENT_DAYS) + 1)),
        Tier::Recent
    );
    assert_eq!(Tier::of(NOW, Some(NOW - days(RECENT_DAYS))), Tier::Log);
    assert_eq!(Tier::of(NOW, Some(NOW - days(LOG_DAYS) + 1)), Tier::Log);
    assert_eq!(Tier::of(NOW, Some(NOW - days(LOG_DAYS))), Tier::Archive);
    assert_eq!(
        Tier::of(NOW, Some(NOW - days(ARCHIVE_DAYS) + 1)),
        Tier::Archive
    );
    assert_eq!(Tier::of(NOW, Some(NOW - days(ARCHIVE_DAYS))), Tier::Core);
    assert_eq!(Tier::of(NOW, Some(NOW - days(10 * 365))), Tier::Core);
}

#[test]
fn a_closed_fact_next_steps_down_when_its_tier_ends() {
    assert_eq!(Tier::next(NOW, None), None, "a live fact never decays");
    assert_eq!(Tier::next(NOW, Some(NOW)), Some(NOW + days(RECENT_DAYS)));
    let a_month_ago = NOW - days(RECENT_DAYS) - DAY_MS;
    assert_eq!(
        Tier::next(NOW, Some(a_month_ago)),
        Some(a_month_ago + days(LOG_DAYS))
    );
    let old = NOW - days(ARCHIVE_DAYS);
    assert_eq!(Tier::next(NOW, Some(old)), None, "core is kept for good");
}

#[test]
fn a_session_closes_with_the_last_of_its_efforts_and_never_while_one_is_open() {
    let last = NOW - days(200);
    assert_eq!(
        closed(last, &[]),
        Some(last),
        "on no effort: its last signal"
    );
    assert_eq!(
        closed(last, &[Some(NOW - days(40)), Some(NOW - days(90))]),
        Some(NOW - days(40))
    );
    assert_eq!(closed(last, &[Some(NOW - days(40)), None]), None);
}

#[test]
fn a_finished_part_fades_from_its_own_close_while_its_effort_is_open() {
    // The session works on the part only: the effort above it being open keeps nothing live.
    let part_done = NOW - days(40);
    let session = closed(NOW - days(41), &[Some(part_done)]);
    assert_eq!(Tier::of(NOW, session), Tier::Log);
}

#[test]
fn a_summary_keeps_when_where_and_what_was_reported_and_the_archive_drops_the_words() {
    let at = NOW - days(60);
    let signals = vec![
        signal(1, at, Kind::Started),
        signal(
            2,
            at + 10,
            Kind::Titled {
                title: "Fix the board".to_owned(),
            },
        ),
        signal(
            3,
            at + 20,
            Kind::Reported {
                words: "tests pass".to_owned(),
            },
        ),
        signal(4, at + 30, Kind::Ended),
    ];
    let summary = Summary::of(&signals).unwrap();
    assert_eq!(summary.session, key("s1"));
    assert_eq!(summary.place, place("feat/a"));
    assert_eq!(
        (summary.first, summary.last, summary.signals),
        (at, at + 30, 4)
    );
    assert_eq!(summary.title.as_deref(), Some("Fix the board"));
    assert_eq!(
        summary.reports,
        vec![Report {
            session: key("s1"),
            at: at + 20,
            words: "tests pass".to_owned(),
        }]
    );
    let archived = summary.archived();
    assert_eq!(archived.title, None);
    assert_eq!(archived.reports, Vec::new(), "the archive keeps no words");
    assert_eq!(
        (archived.first, archived.last, archived.signals),
        (at, at + 30, 4)
    );
    assert_eq!(Summary::of(&[]), None);
}
