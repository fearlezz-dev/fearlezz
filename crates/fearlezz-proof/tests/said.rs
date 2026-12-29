//! What a person's Undo of their own last looks right comes to: everything of theirs on the
//! picture goes, and nothing of anyone else.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

use fearlezz_proof::events::WorkChange;
use fearlezz_proof::review::Verdict;
use fearlezz_proof::said::{Ask, Mine, Named, Said, Say, Taken};
use serde_json::json;

fn right(picture: &str, at: f64) -> Taken {
    Taken::Right(Verdict {
        check: "screens".into(),
        picture: picture.into(),
        key: format!("{picture} shows"),
        by: "writer".into(),
        at,
        run: "r1".into(),
        head: "aaa".into(),
    })
}

fn mine(picture: &str) -> Mine {
    Mine {
        check: "screens".into(),
        picture: picture.into(),
        by: "writer".into(),
    }
}

#[test]
fn a_yes_and_its_undo_in_one_ask_leave_no_verdict() {
    let said = Said::of([right("a", 1.0), Taken::Mine(mine("a"))], vec![]);
    assert!(said.verdicts.is_empty(), "{said:?}");
    assert_eq!(said.mine, [mine("a")]);
    // Nobody else's goes.
    assert!(said.withdrawn.is_empty(), "{said:?}");
    assert!(!said.is_empty());
}

#[test]
fn a_yes_after_the_undo_stands() {
    let said = Said::of([Taken::Mine(mine("a")), right("a", 2.0)], vec![]);
    assert_eq!(said.verdicts.len(), 1, "{said:?}");
    assert_eq!(said.mine, [mine("a")], "the older ones still go first");
}

#[test]
fn an_undo_leaves_a_yes_on_another_picture_and_is_said_once() {
    let taken = [
        right("b", 1.0),
        Taken::Mine(mine("a")),
        Taken::Mine(mine("a")),
    ];
    let said = Said::of(taken, vec![]);
    assert_eq!(said.verdicts[0].picture, "b");
    assert_eq!(said.mine, [mine("a")]);
}

#[test]
fn pages_hear_of_an_undo_of_ones_own_beside_any_other_saying() {
    let named = Named {
        check: "screens".into(),
        picture: "b".into(),
    };
    for beside in [None, Some(right("b", 1.0)), Some(Taken::Back(named))] {
        let taken = beside.into_iter().chain([Taken::Mine(mine("a"))]);
        let change = Said::of(taken, vec![]).change();
        let WorkChange::Said(said) = change else {
            panic!("the undo is lost: {change:?}");
        };
        assert_eq!(said.mine, [mine("a")]);
    }
}

#[test]
fn an_older_page_never_says_mine() {
    let ask: Ask = serde_json::from_value(json!({
        "said": [{"check": "screens", "picture": "a", "say": "take_back", "own": true}],
    }))
    .unwrap();
    assert_eq!(ask.said[0].say, Say::TakeBack);
    assert!(ask.said[0].own && !ask.said[0].mine);
}
