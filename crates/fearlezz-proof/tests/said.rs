//! What a person's Undo of their own last looks right comes to: everything of theirs on the
//! picture goes, and nothing of anyone else.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

use fearlezz_proof::events::WorkChange;
use fearlezz_proof::notes::{Note, NoteState, Region, Side, looked_right, words_key};
use fearlezz_proof::review::Verdict;
use fearlezz_proof::said::{Ask, Mine, Named, Said, Say, Saying, Taken};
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

fn note(id: &str, picture: &str, also: &[&str], words: &str, by: &str) -> Note {
    Note {
        id: id.into(),
        check: "screens".into(),
        picture: picture.into(),
        run: "r1".into(),
        head: "aaa".into(),
        side: Side::After,
        region: Region {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        },
        time: None,
        words: words.into(),
        by: by.into(),
        at: 1.0,
        state: NoteState::Open,
        resolved_by: None,
        link: None,
        also: also.iter().map(|p| (*p).to_owned()).collect(),
    }
}

/// A looks right on `picture` by a page that showed `notes` on it.
fn showing(picture: &str, notes: &serde_json::Value) -> Saying {
    serde_json::from_value(json!({
        "check": "screens", "picture": picture, "say": "looks_right", "notes": notes,
    }))
    .unwrap()
}

#[test]
fn words_are_named_as_the_page_names_them() {
    // The same cases as in the page's notes.test.ts.
    let names = [
        "",
        "Too tight",
        "Much too tight",
        "Gr\u{f6}\u{df}er \u{1f642}",
    ]
    .map(words_key);
    assert_eq!(
        names,
        [
            "cbf29ce484222325",
            "56552541b1b1eb65",
            "ecd53f2709502a7e",
            "f069769052d96452"
        ]
    );
}

#[test]
fn a_note_is_unseen_unless_shown_in_the_words_it_has() {
    let open = [note("n1", "a", &["b"], "Too tight", "admin")];
    let unseen = |saying: &Saying| saying.unseen(&open, "writer").map(|n| n.id.clone());
    let shown = json!([{ "id": "n1", "words": words_key("Too tight") }]);
    let before = json!([{ "id": "n1", "words": words_key("Much too tight") }]);
    let another = json!([{ "id": "n2", "words": words_key("Too tight") }]);
    for picture in ["a", "b"] {
        assert_eq!(unseen(&showing(picture, &shown)), None, "{picture}");
        for not in [json!([]), before.clone(), another.clone()] {
            let found = unseen(&showing(picture, &not));
            assert_eq!(found.as_deref(), Some("n1"), "{picture} {not}");
        }
    }
    assert_eq!(unseen(&showing("c", &json!([]))), None, "on neither");
    // A page from before it could say what it showed.
    let mut older = showing("a", &json!([]));
    older.notes = None;
    assert_eq!(unseen(&older), None);
    assert_eq!(serde_json::to_value(&older).unwrap().get("notes"), None);
}

#[test]
fn only_ones_own_note_goes_by_its_words_alone() {
    let own = showing("a", &json!([{ "words": words_key("Too tight") }]));
    let found = |by: &str, words: &str| {
        let open = [note("n1", "a", &[], words, by)];
        own.unseen(&open, "writer").is_some()
    };
    assert!(!found("writer", "Too tight"));
    assert!(found("writer", "Much too tight"), "edited since");
    assert!(found("admin", "Too tight"), "another person's");
}

#[test]
fn what_a_looks_right_leaves_of_notes_is_what_the_next_finds() {
    let mut open = vec![
        note("n1", "a", &["b", "c"], "Too tight", "admin"),
        note("n2", "z", &[], "Too tight", "admin"),
    ];
    looked_right(&mut open, "screens", "b");
    assert_eq!(open[0].also, ["c"]);
    looked_right(&mut open, "screens", "a");
    let left: Vec<&str> = open.iter().map(|n| n.id.as_str()).collect();
    assert_eq!(left, ["n2"]);
}
