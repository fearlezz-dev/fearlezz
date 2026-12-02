//! Where a session stands, from its signals.

use fearlezz_track::{
    Agent, Ask, Kind, Need, Place, QUIET_MS, Session, SessionKey, Signal, Standing, TURN_MS,
};
use serde_json::json;

const T: i64 = 1_800_000_000_000;

fn key() -> SessionKey {
    SessionKey {
        agent: Agent::ClaudeCode,
        id: "s1".to_owned(),
    }
}

fn signal(n: u64, at: i64, kind: Kind) -> Signal {
    Signal {
        session: key(),
        n,
        at: T + at,
        kind,
        place: None,
        parent: None,
    }
}

fn derive(signals: &[Signal], now: i64) -> Session {
    Session::derive(signals, T + now).unwrap()
}

#[test]
fn no_signals_is_no_session() {
    assert_eq!(Session::derive(&[], T), None);
}

#[test]
fn a_prompt_sets_it_to_work_and_counts_a_turn() {
    let session = derive(
        &[signal(1, 0, Kind::Started), signal(2, 10, Kind::Prompted)],
        20,
    );
    assert_eq!(session.standing, Standing::Working);
    assert_eq!(session.turns, 1);
    assert_eq!(session.since, T + 10, "since the prompt");
    assert_eq!((session.started, session.last), (T, T + 10));
}

#[test]
fn a_heartbeat_keeps_it_at_work_without_moving_since() {
    let session = derive(
        &[signal(1, 0, Kind::Prompted), signal(2, 50, Kind::Working)],
        60,
    );
    assert_eq!(session.standing, Standing::Working);
    assert_eq!(session.since, T);
    assert_eq!(session.last, T + 50);
}

#[test]
fn an_ask_mid_turn_needs_the_person_until_the_agent_works_again() {
    let asked = [
        signal(1, 0, Kind::Prompted),
        signal(
            2,
            10,
            Kind::Asked {
                why: Ask::Permission,
            },
        ),
    ];
    let session = derive(&asked, 20);
    assert_eq!(
        session.standing,
        Standing::NeedsYou {
            why: Need::Permission
        }
    );
    assert_eq!(session.since, T + 10);

    let mut answered = asked.to_vec();
    answered.push(signal(3, 30, Kind::Working));
    let session = derive(&answered, 40);
    assert_eq!(session.standing, Standing::Working);
    assert_eq!(session.since, T + 30);
    assert_eq!(session.turns, 1, "an answer is no new turn");
}

#[test]
fn a_stop_is_the_persons_turn() {
    let session = derive(
        &[signal(1, 0, Kind::Prompted), signal(2, 10, Kind::Stopped)],
        20,
    );
    assert_eq!(session.standing, Standing::NeedsYou { why: Need::Turn });
}

#[test]
fn signals_read_in_order_of_n_once_each() {
    let session = derive(
        &[
            signal(2, 10, Kind::Stopped),
            signal(1, 0, Kind::Prompted),
            signal(2, 10, Kind::Stopped),
        ],
        20,
    );
    assert_eq!(session.standing, Standing::NeedsYou { why: Need::Turn });
    assert_eq!(session.turns, 1);
}

#[test]
fn a_silent_working_session_goes_quiet() {
    let signals = [signal(1, 0, Kind::Prompted), signal(2, 10, Kind::Working)];
    assert_eq!(
        derive(&signals, 10 + QUIET_MS - 1).standing,
        Standing::Working
    );
    let session = derive(&signals, 10 + QUIET_MS);
    assert_eq!(session.standing, Standing::Quiet);
    assert_eq!(session.since, T + 10 + QUIET_MS, "since it went quiet");
}

#[test]
fn a_turn_not_taken_up_for_a_day_goes_quiet_but_an_ask_waits() {
    let stopped = [signal(1, 0, Kind::Prompted), signal(2, 10, Kind::Stopped)];
    assert_eq!(
        derive(&stopped, 10 + TURN_MS - 1).standing,
        Standing::NeedsYou { why: Need::Turn }
    );
    assert_eq!(derive(&stopped, 10 + TURN_MS).standing, Standing::Quiet);

    let asked = [
        signal(1, 0, Kind::Prompted),
        signal(2, 10, Kind::Asked { why: Ask::Input }),
    ];
    assert_eq!(
        derive(&asked, 10 + TURN_MS * 3).standing,
        Standing::NeedsYou { why: Need::Input }
    );
}

#[test]
fn an_ended_session_stays_ended() {
    let session = derive(
        &[signal(1, 0, Kind::Prompted), signal(2, 10, Kind::Ended)],
        10 + TURN_MS * 3,
    );
    assert_eq!(session.standing, Standing::Ended);
    assert_eq!(session.since, T + 10);
}

#[test]
fn each_part_of_the_place_is_the_newest_that_named_it() {
    let mut first = signal(1, 0, Kind::Started);
    first.place = Some(Place {
        repository: Some("owner/repo".to_owned()),
        branch: Some("main".to_owned()),
        folder: Some("repo".to_owned()),
    });
    let mut moved = signal(2, 10, Kind::Prompted);
    moved.place = Some(Place {
        branch: Some("fix/x".to_owned()),
        ..Place::default()
    });
    let session = derive(&[first, moved], 20);
    assert_eq!(session.place.repository.as_deref(), Some("owner/repo"));
    assert_eq!(session.place.branch.as_deref(), Some("fix/x"));
    assert_eq!(session.place.folder.as_deref(), Some("repo"));
}

#[test]
fn a_signal_reads_as_the_companion_sends_it() {
    let sent = json!({
        "session": {"agent": "codex", "id": "abc"},
        "n": 3,
        "at": T,
        "kind": "asked",
        "why": "permission",
        "place": {"repository": "owner/repo", "branch": "main"},
        "parent": {"agent": "codex", "id": "root"},
    });
    let signal: Signal = serde_json::from_value(sent.clone()).unwrap();
    assert_eq!(
        signal.kind,
        Kind::Asked {
            why: Ask::Permission
        }
    );
    assert_eq!(serde_json::to_value(&signal).unwrap(), sent, "round trips");
}

#[test]
fn an_agent_the_host_does_not_know_reads_as_other() {
    let signal: Signal = serde_json::from_value(json!({
        "session": {"agent": "windsurf", "id": "w"},
        "n": 1,
        "at": T,
        "kind": "started",
    }))
    .unwrap();
    assert_eq!(signal.session.agent, Agent::Other);
}

#[test]
fn a_session_reads_flat_for_the_board() {
    let session = derive(
        &[signal(1, 0, Kind::Prompted), signal(2, 10, Kind::Stopped)],
        20,
    );
    let shown = serde_json::to_value(&session).unwrap();
    assert_eq!(shown["standing"], "needs_you");
    assert_eq!(shown["why"], "turn");
    assert_eq!(shown["key"]["agent"], "claude_code");
}
