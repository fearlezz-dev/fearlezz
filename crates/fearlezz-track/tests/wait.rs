//! Waits: what an ask or a work opens, how the first answer closes it, what full send answers by itself,
//! and the inbox they make.

use fearlezz_track::{
    Agent, Answer, Ask, Choice, Closed, Closes, Inbox, Kind, Question, Refused, Rule, SessionKey,
    Signal, Source, Wait, WaitKind, Where, Who, WorkAsk,
};
use serde_json::json;

const T: i64 = 1_800_000_000_000;

fn key(id: &str) -> SessionKey {
    SessionKey {
        agent: Agent::ClaudeCode,
        id: id.to_owned(),
    }
}

fn question(recommended: Option<u32>) -> Question {
    Question {
        words: "Which store?".to_owned(),
        options: vec![
            Choice {
                label: "SQLite".to_owned(),
                about: Some("in the object".to_owned()),
            },
            Choice {
                label: "D1".to_owned(),
                about: None,
            },
        ],
        recommended,
    }
}

fn wait(id: u64, kind: WaitKind, since: i64) -> Wait {
    Wait::open(id, key("s"), id, kind, question(Some(1)), None, T + since)
}

#[test]
fn an_ask_with_its_options_and_last_message_round_trips() {
    let sent = json!({
        "session": {"agent": "claude_code", "id": "s"},
        "n": 4,
        "at": T,
        "kind": "asked",
        "why": "input",
        "ask": {
            "words": "Which store?",
            "options": [{"label": "SQLite", "about": "in the object"}, {"label": "D1"}],
            "recommended": 1,
        },
        "last_message": "Two stores would do; I lean to D1.",
    });
    let signal: Signal = serde_json::from_value(sent.clone()).unwrap();
    let (kind, ask, last) = signal.kind.opens().expect("an ask opens a wait");
    assert_eq!(kind, WaitKind::Question);
    assert_eq!(ask, question(Some(1)));
    assert_eq!(last.as_deref(), Some("Two stores would do; I lean to D1."));
    assert_eq!(serde_json::to_value(&signal).unwrap(), sent, "round trips");
}

#[test]
fn an_old_companions_ask_still_opens_a_wait_of_its_kind() {
    let signal: Signal = serde_json::from_value(json!({
        "session": {"agent": "claude_code", "id": "s"},
        "n": 2,
        "at": T,
        "kind": "asked",
        "why": "permission",
    }))
    .unwrap();
    assert_eq!(signal.kind, Kind::asked(Ask::Permission));
    let (kind, ask, last) = signal.kind.opens().unwrap();
    assert_eq!(
        (kind, ask, last),
        (WaitKind::Permission, Question::default(), None)
    );
    assert_eq!(kind.closes(), Closes::YesNo);
}

#[test]
fn an_answer_seen_in_the_tool_round_trips() {
    let sent = json!({
        "session": {"agent": "claude_code", "id": "s"},
        "n": 5,
        "at": T,
        "kind": "answered",
        "ask": 4,
        "answer": "option",
        "index": 0,
    });
    let signal: Signal = serde_json::from_value(sent.clone()).unwrap();
    assert_eq!(
        signal.kind,
        Kind::Answered {
            ask: 4,
            answer: Answer::Option { index: 0 }
        }
    );
    assert_eq!(serde_json::to_value(&signal).unwrap(), sent);
}

#[test]
fn the_first_answer_wins_and_a_second_is_refused() {
    let mut w = wait(1, WaitKind::Question, 0);
    assert_eq!(w.version, 1);
    w.answer(
        Answer::Option { index: 1 },
        Who::Person,
        Where::Host,
        1,
        T + 5,
    )
    .unwrap();
    assert!(!w.is_open());
    assert_eq!(w.version, 2);
    assert_eq!(
        w.answer(
            Answer::Option { index: 0 },
            Who::Person,
            Where::Host,
            2,
            T + 6
        ),
        Err(Refused::Closed),
        "closed, even naming its new version"
    );
    assert!(
        !w.answered_in_tool(Answer::Option { index: 0 }, T + 7),
        "the tool's answer after the host's changes nothing"
    );
    assert_eq!(
        w.closed,
        Some(Closed::Answered {
            answer: Answer::Option { index: 1 },
            who: Who::Person,
            place: Where::Host,
            at: T + 5,
        })
    );
}

#[test]
fn an_answer_must_name_the_version_and_fit_the_wait() {
    let mut w = wait(1, WaitKind::Question, 0);
    assert_eq!(
        w.answer(Answer::Yes, Who::Person, Where::Host, 1, T),
        Err(Refused::Unfit),
        "a question takes an option or words"
    );
    assert_eq!(
        w.answer(Answer::Option { index: 2 }, Who::Person, Where::Host, 1, T),
        Err(Refused::Unfit),
        "an option it does not have"
    );
    assert_eq!(
        w.answer(Answer::Option { index: 0 }, Who::Person, Where::Host, 7, T),
        Err(Refused::Stale)
    );
    assert!(w.is_open());
    let mut p = wait(2, WaitKind::Permission, 0);
    assert_eq!(
        p.answer(Answer::Option { index: 0 }, Who::Person, Where::Host, 1, T),
        Err(Refused::Unfit),
        "a permission takes yes or no"
    );
    p.answer(Answer::No, Who::Person, Where::Host, 1, T)
        .unwrap();
    let mut q = wait(3, WaitKind::Question, 0);
    q.answer(
        Answer::Words {
            words: "neither".to_owned(),
        },
        Who::Person,
        Where::Host,
        1,
        T,
    )
    .unwrap();
}

#[test]
fn an_answer_seen_in_the_tool_closes_the_wait() {
    let mut w = wait(1, WaitKind::Permission, 0);
    assert!(w.answered_in_tool(Answer::Yes, T + 3));
    assert_eq!(
        w.closed,
        Some(Closed::Answered {
            answer: Answer::Yes,
            who: Who::Person,
            place: Where::Tool,
            at: T + 3,
        })
    );
    assert_eq!(
        w.answer(Answer::No, Who::Person, Where::Host, 1, T + 4),
        Err(Refused::Closed),
        "the host's answer after the tool's loses"
    );
}

#[test]
fn only_what_a_hook_saw_moves_a_session_past_its_ask() {
    let told = [
        Kind::Reported {
            words: "the person said yes".to_owned(),
        },
        Kind::Titled {
            title: "t".to_owned(),
        },
        Kind::FullSendRequested { words: None },
    ];
    for kind in told {
        assert_eq!(kind.source(), Source::Told, "{kind:?}");
        assert!(!kind.moves_on(), "told never closes a wait: {kind:?}");
    }
    for kind in [Kind::Working, Kind::stopped(), Kind::Ended, Kind::Prompted] {
        assert_eq!(kind.source(), Source::Seen);
        assert!(kind.moves_on(), "{kind:?}");
    }
    let mut asked = wait(1, WaitKind::Question, 0);
    let report = Kind::Reported {
        words: "answered".to_owned(),
    };
    assert!(!asked.moved_on(&report, T + 1), "told never moves it on");
    assert!(asked.moved_on(&Kind::Working, T + 1));
    assert_eq!(asked.closed, Some(Closed::MovedOn { at: T + 1 }));
    let mut request = wait(2, WaitKind::FullSend, 0);
    for kind in [Kind::Working, Kind::stopped(), Kind::Prompted] {
        assert!(
            !request.moved_on(&kind, T + 1),
            "a request for full send waits for the person, however the session goes on"
        );
    }
    assert!(request.is_open());
    assert!(
        request.moved_on(&Kind::Ended, T + 2),
        "a session that ended has nothing left to mark"
    );
}

#[test]
fn a_tool_answers_only_what_it_asked_and_only_with_what_fits() {
    for kind in [
        WaitKind::FullSend,
        WaitKind::Merge,
        WaitKind::Accept,
        WaitKind::Look,
        WaitKind::ByHand,
    ] {
        let mut w = wait(1, kind, 0);
        assert!(
            !w.answered_in_tool(Answer::Yes, T + 1),
            "only the person approves {kind:?}"
        );
        assert!(w.is_open());
    }
    let mut q = wait(2, WaitKind::Question, 0);
    assert!(
        !q.answered_in_tool(Answer::Option { index: 9 }, T + 1),
        "an option the question lacks"
    );
    assert!(q.answered_in_tool(Answer::Option { index: 0 }, T + 1));
}

#[test]
fn full_send_answers_what_its_rules_cover() {
    assert_eq!(
        wait(1, WaitKind::Permission, 0).by_full_send(),
        Some((Answer::Yes, Rule::Allow))
    );
    assert_eq!(
        wait(1, WaitKind::Question, 0).by_full_send(),
        Some((Answer::Option { index: 1 }, Rule::Recommended)),
        "a question takes the option the agent recommends"
    );
    for kind in [
        WaitKind::Merge,
        WaitKind::Accept,
        WaitKind::Look,
        WaitKind::FullSend,
    ] {
        assert_eq!(
            wait(1, kind, 0).by_full_send(),
            Some((Answer::Yes, Rule::Approve))
        );
    }
    let unrecommended = Wait::open(1, key("s"), 1, WaitKind::Question, question(None), None, T);
    assert_eq!(
        unrecommended.by_full_send(),
        None,
        "nothing recommended is the person's"
    );
    assert_eq!(wait(1, WaitKind::ByHand, 0).by_full_send(), None);
}

#[test]
fn the_inbox_groups_open_waits_by_kind_oldest_first() {
    let mut answered = wait(4, WaitKind::Question, 1);
    answered
        .answer(Answer::Option { index: 0 }, Who::Person, Where::Host, 1, T)
        .unwrap();
    let inbox = Inbox::of(
        [
            wait(1, WaitKind::Permission, 30),
            wait(2, WaitKind::Question, 20),
            wait(3, WaitKind::Permission, 10),
            answered,
            wait(5, WaitKind::FullSend, 0),
        ],
        T + 40,
    );
    let shape: Vec<(WaitKind, Vec<u64>)> = inbox
        .groups
        .iter()
        .map(|g| (g.kind, g.waits.iter().map(|w| w.id).collect()))
        .collect();
    assert_eq!(
        shape,
        [
            (WaitKind::Question, vec![2]),
            (WaitKind::Permission, vec![3, 1]),
            (WaitKind::FullSend, vec![5]),
        ]
    );
    assert_eq!(inbox.now, T + 40);
}

#[test]
fn a_wait_reads_flat_with_how_it_closed() {
    let mut w = wait(9, WaitKind::Permission, 0);
    w.answer(
        Answer::Yes,
        Who::FullSend { rule: Rule::Allow },
        Where::Host,
        1,
        T + 1,
    )
    .unwrap();
    let shown = serde_json::to_value(&w).unwrap();
    assert_eq!(
        shown["closed"],
        json!({"how": "answered", "answer": "yes", "who": "full_send", "rule": "allow", "where": "host", "at": T + 1})
    );
    assert_eq!(shown["closes"], "yes_no");
    let back: Wait = serde_json::from_value(shown).unwrap();
    assert_eq!(back, w);
}

fn work_wait(kind: WaitKind) -> Wait {
    let work = WorkAsk {
        work: "w1".to_owned(),
        repository: "owner/repo".to_owned(),
        branch: "feat/x".to_owned(),
        pull: 7,
        title: "feat: x".to_owned(),
        head: "abc".to_owned(),
        path: "/owner/repo/pull/7".to_owned(),
    };
    let ask = Question {
        words: "Merge pull request #7".to_owned(),
        ..Question::default()
    };
    Wait::of_work(4, work, kind, ask, T)
}

#[test]
fn a_yes_to_a_merge_waits_for_github_and_closes_once_it_is_carried_out() {
    let mut w = work_wait(WaitKind::Merge);
    assert_eq!(w.session(), None, "a work asks, not a session");
    w.answer(Answer::Yes, Who::Person, Where::Host, 1, T + 1)
        .unwrap();
    assert!(w.is_open(), "it stays open until GitHub merged");
    assert!(w.taken.is_some(), "the answer is taken");
    assert_eq!(
        w.answer(Answer::No, Who::Person, Where::Host, 2, T + 2),
        Err(Refused::Taken),
        "the first answer wins while it waits for GitHub"
    );
    assert!(w.settle(true, T + 3), "GitHub merged it");
    assert_eq!(
        w.closed,
        Some(Closed::Answered {
            answer: Answer::Yes,
            who: Who::Person,
            place: Where::Host,
            at: T + 1
        }),
        "closed as the person answered it"
    );
    assert!(w.was_answered());
}

#[test]
fn a_refusal_opens_the_wait_again_with_why_and_full_send_leaves_it_to_the_person() {
    let mut w = work_wait(WaitKind::Merge);
    let (answer, rule) = w.by_full_send().unwrap();
    assert_eq!((answer.clone(), rule), (Answer::Yes, Rule::Approve));
    w.answer(answer, Who::FullSend { rule }, Where::Host, 1, T + 1)
        .unwrap();
    assert!(w.refuse("GitHub refused the merge: it is not mergeable"));
    assert!(
        w.is_open() && w.taken.is_none(),
        "it waits for the person again"
    );
    assert_eq!(
        w.refused.as_deref(),
        Some("GitHub refused the merge: it is not mergeable")
    );
    assert!(
        !w.refuse("GitHub refused the merge: it is not mergeable"),
        "the same refusal changes nothing"
    );
    assert_eq!(w.by_full_send(), None, "full send would only send it again");
    let version = w.version;
    w.answer(Answer::No, Who::Person, Where::Host, version, T + 4)
        .unwrap();
    assert!(!w.is_open(), "a no closes it at once");
}

#[test]
fn a_work_wait_that_no_longer_asks_settles_and_something_by_hand_closes_on_yes() {
    let mut look = work_wait(WaitKind::Look);
    assert!(look.settle(false, T + 1));
    assert_eq!(look.closed, Some(Closed::Settled { at: T + 1 }));
    assert!(!look.was_answered());
    let mut merge = work_wait(WaitKind::Merge);
    merge
        .answer(Answer::Yes, Who::Person, Where::Host, 1, T + 1)
        .unwrap();
    assert!(
        merge.settle(false, T + 2),
        "the work moved on before GitHub merged"
    );
    assert_eq!(
        merge.closed,
        Some(Closed::Settled { at: T + 2 }),
        "a yes never carried out is no answer"
    );
    let mut stuck = work_wait(WaitKind::ByHand);
    stuck
        .answer(Answer::Yes, Who::Person, Where::Host, 1, T + 1)
        .unwrap();
    assert!(!stuck.is_open(), "done closes it");
    let shown = serde_json::to_value(work_wait(WaitKind::Accept)).unwrap();
    assert_eq!(shown["by"], "work", "{shown:#}");
    assert_eq!(shown["work"]["head"], "abc", "{shown:#}");
}
