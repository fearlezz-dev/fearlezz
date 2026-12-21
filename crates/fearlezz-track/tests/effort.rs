//! Efforts: how they nest, link, roll up where their sessions stand, and show each session's
//! latest word.

use std::collections::BTreeSet;

use fearlezz_track::{
    Agent, Attachment, Detail, Done, Effort, EffortRef, Event, Facts, Finished, Happened, Kind,
    Link, LinkGroup, LinkKind, Rolled, Session, SessionKey, Signal, Source, Wait, WaitKind,
};
use serde_json::json;

const T: i64 = 1_800_000_000_000;

fn key(id: &str) -> SessionKey {
    SessionKey {
        agent: Agent::Codex,
        id: id.to_owned(),
    }
}

fn session(id: &str, kinds: Vec<Kind>) -> Session {
    let signals: Vec<Signal> = kinds
        .into_iter()
        .enumerate()
        .map(|(i, kind)| Signal {
            session: key(id),
            n: i as u64 + 1,
            at: T + i as i64,
            kind,
            place: None,
            parent: None,
        })
        .collect();
    Session::derive(&signals, T + 100).unwrap()
}

fn effort(id: u64, parent: Option<u64>) -> Effort {
    Effort {
        id,
        title: format!("effort {id}"),
        parent,
        done: Done::Landed,
        made: T + id as i64,
        by: Source::Person,
        finished: None,
    }
}

fn attach(id: &str, effort: u64, by: Source) -> Attachment {
    Attachment {
        session: key(id),
        effort,
        by,
        at: T,
    }
}

#[test]
fn efforts_nest_and_roll_up_the_most_pressing_standing() {
    // 1 holds 2, which holds 3; 4 stands alone with no session.
    let efforts = [
        effort(1, None),
        effort(2, Some(1)),
        effort(3, Some(2)),
        effort(4, None),
    ];
    let sessions = [
        session("top", vec![Kind::Started, Kind::Ended]),
        session("middle", vec![Kind::Working]),
        session("deep", vec![Kind::Prompted, Kind::stopped()]),
    ];
    let attachments = [
        attach("top", 1, Source::Person),
        attach("middle", 2, Source::Told),
        attach("deep", 3, Source::Seen),
    ];
    let facts = Facts {
        efforts: &efforts,
        attachments: &attachments,
        sessions: &sessions,
        waits: &[],
    };
    let tree = facts.tree(T + 100);
    let tops: Vec<u64> = tree.efforts.iter().map(|r| r.effort.id).collect();
    assert_eq!(tops, [4, 1], "the efforts part of none, newest first");
    let one = &tree.efforts[1];
    assert_eq!(
        one.standing,
        Rolled::NeedsYou,
        "a part's part whose turn ended needs the person, up to the top"
    );
    assert_eq!(one.parts[0].effort.id, 2);
    assert_eq!(one.parts[0].parts[0].effort.id, 3);
    assert_eq!(one.parts[0].parts[0].sessions[0].by, Source::Seen);
    assert_eq!(tree.efforts[0].standing, Rolled::Idle, "no session yet");

    // Without the deep session, the middle one at work is the most pressing.
    let facts = Facts {
        attachments: &attachments[..2],
        ..facts
    };
    assert_eq!(facts.tree(T + 100).efforts[1].standing, Rolled::Working);
}

#[test]
fn an_open_wait_makes_its_effort_need_the_person() {
    let efforts = [effort(1, None)];
    let sessions = [session("w", vec![Kind::Working])];
    let attachments = [attach("w", 1, Source::Told)];
    let waits = [Wait::open(
        1,
        key("w"),
        9,
        WaitKind::FullSend,
        Default::default(),
        None,
        T,
    )];
    let facts = Facts {
        efforts: &efforts,
        attachments: &attachments,
        sessions: &sessions,
        waits: &waits,
    };
    assert_eq!(facts.tree(T).efforts[0].standing, Rolled::NeedsYou);
}

#[test]
fn a_part_of_cycle_never_loops() {
    let efforts = [effort(1, Some(2)), effort(2, Some(1))];
    let facts = Facts {
        efforts: &efforts,
        attachments: &[],
        sessions: &[],
        waits: &[],
    };
    let mut seen = BTreeSet::new();
    let row = facts.row(&efforts[0], &mut seen);
    assert_eq!(row.parts.len(), 1, "the other effort once");
    assert_eq!(row.parts[0].parts, [], "and never the first again");
}

#[test]
fn links_of_all_eight_kinds_round_trip_in_five_groups() {
    let names = [
        ("part_of", LinkGroup::Structure),
        ("came_from", LinkGroup::Lineage),
        ("replaces", LinkGroup::Lineage),
        ("waits_on", LinkGroup::Order),
        ("stacked_on", LinkGroup::Order),
        ("caused_by", LinkGroup::Cause),
        ("shares_ground_with", LinkGroup::Context),
        ("refers_to", LinkGroup::Context),
    ];
    for (kind, (name, group)) in LinkKind::ALL.into_iter().zip(names) {
        let link = Link {
            from: 1,
            link: kind,
            to: 2,
            by: Source::Told,
            at: T,
        };
        let sent = serde_json::to_value(&link).unwrap();
        assert_eq!(sent["link"], name);
        assert_eq!(serde_json::from_value::<Link>(sent).unwrap(), link);
        assert_eq!(kind.group(), group, "{name}");
    }
}

#[test]
fn a_told_link_names_its_efforts_by_id_or_title() {
    let signal: Signal = serde_json::from_value(json!({
        "session": {"agent": "codex", "id": "l"},
        "n": 3,
        "at": T,
        "kind": "linked",
        "from": {"title": "the inbox"},
        "link": "waits_on",
        "to": {"id": 7},
    }))
    .unwrap();
    assert_eq!(
        signal.kind,
        Kind::Linked {
            from: EffortRef::Title("the inbox".to_owned()),
            link: LinkKind::WaitsOn,
            to: EffortRef::Id(7),
        }
    );
    assert_eq!(signal.kind.source(), Source::Told);
}

#[test]
fn the_tree_shows_each_sessions_latest_word_and_title() {
    let reporting = session(
        "r",
        vec![
            Kind::Prompted,
            Kind::Reported {
                words: "reading the store".to_owned(),
            },
            Kind::Titled {
                title: "Build the inbox".to_owned(),
            },
            Kind::Reported {
                words: "writing the tests".to_owned(),
            },
        ],
    );
    assert_eq!(
        reporting.standing,
        fearlezz_track::Standing::Working,
        "what is told leaves the standing"
    );
    assert_eq!(reporting.since, T, "since the prompt, not the report");
    let efforts = [effort(1, None)];
    let sessions = [reporting];
    let attachments = [attach("r", 1, Source::Told)];
    let facts = Facts {
        efforts: &efforts,
        attachments: &attachments,
        sessions: &sessions,
        waits: &[],
    };
    let tree = facts.tree(T + 100);
    let shown = &tree.efforts[0].sessions[0].session;
    let word = shown.word.as_ref().unwrap();
    assert_eq!((word.words.as_str(), word.at), ("writing the tests", T + 3));
    assert_eq!(shown.title.as_deref(), Some("Build the inbox"));
}

#[test]
fn one_effort_in_full_lists_its_links_and_what_happened_newest_first() {
    let efforts = [effort(1, None), effort(2, Some(1))];
    let sessions = [session("d", vec![Kind::Working])];
    let attachments = [attach("d", 1, Source::Person), attach("x", 2, Source::Told)];
    let facts = Facts {
        efforts: &efforts,
        attachments: &attachments,
        sessions: &sessions,
        waits: &[],
    };
    let row = facts.row(&efforts[0], &mut BTreeSet::new());
    let links = vec![
        Link {
            from: 2,
            link: LinkKind::PartOf,
            to: 1,
            by: Source::Person,
            at: T + 5,
        },
        Link {
            from: 2,
            link: LinkKind::RefersTo,
            to: 3,
            by: Source::Told,
            at: T + 6,
        },
    ];
    let report = fearlezz_track::Report {
        session: key("d"),
        at: T + 7,
        words: "done soon".to_owned(),
    };
    let detail = Detail::of(T + 10, row, links, &attachments, &[report], &[]);
    assert_eq!(detail.links.len(), 1, "only links from or to it");
    let what: Vec<&str> = detail
        .events
        .iter()
        .map(|e| match &e.happened {
            Happened::Attached { .. } => "attached",
            Happened::Linked { .. } => "linked",
            Happened::Reported { .. } => "reported",
            Happened::Waited { .. } => "waited",
            Happened::Finished { .. } => "finished",
        })
        .collect();
    assert_eq!(what, ["reported", "linked", "attached"]);
}

#[test]
fn an_agent_names_efforts_that_land_and_the_person_keeps_theirs_by_hand() {
    assert_eq!(Done::named_by(Source::Told), Done::Landed);
    assert_eq!(Done::named_by(Source::Seen), Done::Landed);
    assert_eq!(Done::named_by(Source::Person), Done::ByHand);
}

#[test]
fn a_merge_closes_only_an_open_effort_that_lands() {
    let mut landed = effort(1, None);
    assert!(
        landed.closes_on_merge(),
        "its pull requests merged is its rule"
    );
    landed.finished = Some(Finished {
        at: T,
        by: Source::Person,
    });
    assert!(!landed.closes_on_merge(), "already finished");
    for done in [Done::Proven, Done::Released, Done::ByHand] {
        let other = Effort {
            done,
            ..effort(2, None)
        };
        assert!(
            !other.closes_on_merge(),
            "{done:?} is not closed by a merge"
        );
    }
}

#[test]
fn a_finished_effort_says_when_and_how_and_its_page_shows_it() {
    let mut finished = effort(1, None);
    finished.finished = Some(Finished {
        at: T + 9,
        by: Source::Seen,
    });
    let written = serde_json::to_value(&finished).unwrap();
    assert_eq!(written["finished"], json!({"at": T + 9, "by": "seen"}));
    let open = serde_json::to_value(effort(2, None)).unwrap();
    assert!(
        open.get("finished").is_none(),
        "an open effort has none: {open}"
    );
    let old: Effort = serde_json::from_value(json!({
        "id": 3, "title": "kept before", "done": "by_hand", "made": T, "by": "person"
    }))
    .unwrap();
    assert_eq!(old.finished, None, "an effort kept before reads as open");

    let attachments = [attach("f", 1, Source::Told)];
    let sessions = [session("f", vec![Kind::Started])];
    let efforts = [finished];
    let facts = Facts {
        efforts: &efforts,
        attachments: &attachments,
        sessions: &sessions,
        waits: &[],
    };
    let row = facts.row(&efforts[0], &mut BTreeSet::new());
    let detail = Detail::of(T + 10, row, Vec::new(), &attachments, &[], &[]);
    match &detail.events[0] {
        Event {
            at,
            happened: Happened::Finished { by },
        } => assert_eq!((*at, *by), (T + 9, Source::Seen)),
        other => panic!("newest is that it finished: {other:?}"),
    }
}
