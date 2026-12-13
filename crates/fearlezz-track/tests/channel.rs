//! The way back to the companion, and what a request for a session's status finds.

use fearlezz_track::{
    Agent, Answer, Ask, Delivered, Down, Kind, SessionKey, Signal, StatusAnswer, Who,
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

fn stopped(words: &str) -> Kind {
    Kind::Stopped {
        last_message: Some(words.to_owned()),
    }
}

#[test]
fn a_session_at_work_has_its_companion_asked() {
    let signals = [signal(1, 0, Kind::Prompted), signal(2, 10, Kind::Working)];
    assert_eq!(StatusAnswer::of(&signals, T + 20), StatusAnswer::Delivered);
}

#[test]
fn an_idle_session_answers_with_its_last_word() {
    let signals = [
        signal(1, 0, Kind::Prompted),
        signal(2, 10, stopped("Done: the store is SQLite now.")),
    ];
    assert_eq!(
        StatusAnswer::of(&signals, T + 20),
        StatusAnswer::Idle {
            last_word: Some("Done: the store is SQLite now.".into())
        },
        "a stopped turn is its last word"
    );
    let asking = [
        signal(1, 0, Kind::Prompted),
        signal(
            2,
            10,
            Kind::Asked {
                why: Ask::Permission,
                wait: None,
                ask: None,
                last_message: Some("I need to run the migration.".into()),
            },
        ),
    ];
    assert_eq!(
        StatusAnswer::of(&asking, T + 20),
        StatusAnswer::Idle {
            last_word: Some("I need to run the migration.".into())
        },
        "an ask's last message is the last word"
    );
}

#[test]
fn an_ended_session_answers_ended_with_its_last_word() {
    let signals = [
        signal(1, 0, Kind::Prompted),
        signal(2, 10, stopped("All green.")),
        signal(3, 20, Kind::Ended),
    ];
    assert_eq!(
        StatusAnswer::of(&signals, T + 30),
        StatusAnswer::Ended {
            last_word: Some("All green.".into())
        }
    );
}

#[test]
fn a_report_since_the_session_last_moved_still_stands() {
    let mut signals = vec![
        signal(1, 0, Kind::Prompted),
        signal(2, 10, Kind::Working),
        signal(
            3,
            20,
            Kind::Reported {
                words: "STATUS: halfway".into(),
            },
        ),
    ];
    assert_eq!(
        StatusAnswer::of(&signals, T + 30),
        StatusAnswer::Reported {
            words: "STATUS: halfway".into(),
            at: T + 20
        },
        "already reported"
    );
    signals.push(signal(4, 40, Kind::Working));
    assert_eq!(
        StatusAnswer::of(&signals, T + 50),
        StatusAnswer::Delivered,
        "once it moved on the report is old"
    );
}

#[test]
fn down_messages_read_as_the_space_sends_them_and_unknown_ones_pass() {
    let answered = Down::Answered(Delivered {
        session: key(),
        n: 4,
        answer: Answer::Option { index: 1 },
        who: Who::Person,
    });
    assert_eq!(
        serde_json::to_value(&answered).unwrap(),
        json!({"kind": "answered", "session": {"agent": "claude_code", "id": "s1"}, "n": 4, "answer": "option", "index": 1, "who": "person"})
    );
    let read: Down = serde_json::from_value(json!({"kind": "something_new", "extra": 1})).unwrap();
    assert_eq!(
        read,
        Down::Other,
        "a newer space never breaks an older companion"
    );
}

#[test]
fn an_older_companions_stop_reads_without_a_message() {
    let read: Signal = serde_json::from_value(json!({
        "session": {"agent": "claude_code", "id": "s1"}, "n": 2, "at": T, "kind": "stopped"
    }))
    .unwrap();
    assert_eq!(read.kind, Kind::stopped());
}
