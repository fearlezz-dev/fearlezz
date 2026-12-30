//! An early yes, a looks right on a still of a local run: what it is about, and when it counts
//! for the pictures CI took.

use std::collections::BTreeMap;

use fearlezz_proof::Proof;
use fearlezz_proof::early::{Early, Seen};
use fearlezz_proof::events::{Run, RunCheck, RunState, Source};
use fearlezz_proof::look::{Change, Item, Look, Parts};
use fearlezz_proof::media::{Comparison, Pair, Verdict as Likeness};
use fearlezz_proof::notes::{Note, NoteState, Region, Side};
use fearlezz_proof::review::{self, Actions, Review, Standing, State, Verdict};

const HEAD: &str = "bbb";

fn still(change: Change) -> Item {
    Item {
        name: "card.png".into(),
        kind: "still".into(),
        change,
        summary: String::new(),
        before: (change != Change::New).then(|| "before".into()),
        after: (change != Change::Gone).then(|| "after".into()),
        comparison: (change == Change::Changed).then(|| comparison(&[[10, 10, 50, 30]])),
        varies: None,
        flaky: false,
        diff: None,
        webp: None,
        marks: None,
        blank: None,
        before_marks: None,
        parts: None,
    }
}

fn comparison(boxes: &[[u32; 4]]) -> Comparison {
    Comparison {
        verdict: Likeness::Changed,
        still: true,
        size_before: (640, 400),
        size_after: (640, 400),
        total_before: 0.0,
        total_after: 0.0,
        max_shift: 0.0,
        max_shift_at: None,
        tail: None,
        longer: None,
        marks_changed: false,
        timeline: Vec::new(),
        tint: None,
        parts: Vec::new(),
        spots: Vec::new(),
        states_before: 1,
        states_after: 1,
        moments: Vec::new(),
        pairs: vec![Pair {
            before: 0,
            after: 0,
            before_frame: 0,
            after_frame: 0,
            before_at: 0.0,
            after_at: 0.0,
            px: 40,
            boxes: boxes.to_vec(),
        }],
    }
}

/// A finished CI run of the head, on leg `leg`, whose check `screens` took `card.png` with the
/// after `key`.
fn ci(id: &str, leg: Option<&str>, key: &str) -> (Run, Option<Proof>) {
    let look = Look {
        check: "screens".into(),
        base_commit: "base".into(),
        base_result: "passed".into(),
        no_before: None,
        note: None,
        items: vec![still(Change::Changed)],
        dir: std::path::PathBuf::default(),
    };
    let run = Run {
        id: id.into(),
        head: HEAD.into(),
        base: "main".into(),
        source: Source::Ci {
            job: "proof".into(),
            run_url: None,
            run_id: 1,
            run_attempt: 1,
            runner_name: format!("runner {id}"),
            leg: leg.map(Into::into),
            planned: leg
                .map(|_| vec!["one".into(), "two".into()])
                .unwrap_or_default(),
            workflow: None,
            gate: false,
            turn: None,
        },
        state: RunState::Done,
        opened: 1.0,
        checks: vec![RunCheck {
            id: "screens".into(),
            started: Some(1.0),
            entry: None,
            keys: BTreeMap::from([("card.png".into(), key.into())]),
            since: BTreeMap::new(),
            look: Some(look.clone()),
        }],
        unshown: Vec::new(),
    };
    let proof = Proof {
        looks: vec![look],
        ..Proof::new(HEAD.into(), HEAD.into(), "main".into())
    };
    (run, Some(proof))
}

/// A yes on `card.png` showing `key`, that counts for the runs named.
fn early(key: &str, counted: &[&str]) -> Early {
    Early {
        check: "screens".into(),
        picture: "card.png".into(),
        key: key.into(),
        looked: None,
        by: "writer".into(),
        at: 5.0,
        run: "local".into(),
        head: "aaa".into(),
        counted: counted.iter().map(|&r| r.into()).collect(),
    }
}

fn note(picture: &str) -> Note {
    Note {
        id: "n1".into(),
        check: "screens".into(),
        picture: picture.into(),
        run: "local".into(),
        head: "aaa".into(),
        side: Side::After,
        region: Region {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        },
        time: None,
        words: "Too tight".into(),
        by: "writer".into(),
        at: 6.0,
        state: NoteState::Open,
        resolved_by: None,
        link: None,
        also: Vec::new(),
    }
}

fn judged(runs: &[(Run, Option<Proof>)], early: &[Early], notes: &[Note]) -> Review {
    review::review(HEAD, runs, &Actions::default(), &[], early, notes, None)
}

#[test]
fn a_yes_counts_only_for_the_run_the_host_named_on_it() {
    let runs = [ci("r1", None, "k1")];
    let review = judged(&runs, &[early("k1", &["r1"])], &[]);
    assert_eq!(review.state, State::Approved, "{review:#?}");
    let picture = &review.pictures[0];
    assert!(picture.early, "{picture:#?}");
    let verdict = picture.verdict.as_ref().unwrap();
    assert_eq!(
        (verdict.by.as_str(), verdict.run.as_str()),
        ("writer", "local")
    );

    // Not settled for this run (another run, nobody asked, or GitHub said no): it waits, though
    // the picture is the very same.
    for counted in [&[][..], &["r0"][..]] {
        let review = judged(&runs, &[early("k1", counted)], &[]);
        assert_eq!(review.state, State::Waits, "{counted:?}");
        assert_eq!(review.pictures[0].verdict, None, "{counted:?}");
        assert!(!review.pictures[0].early, "{counted:?}");
    }
}

#[test]
fn a_yes_never_counts_for_another_picture_check_or_content() {
    let runs = [ci("r1", None, "k1")];
    let other = |change: fn(&mut Early)| {
        let mut yes = early("k1", &["r1"]);
        change(&mut yes);
        judged(&runs, &[yes], &[]).state
    };
    assert_eq!(other(|_| {}), State::Approved);
    assert_eq!(other(|y| y.picture = "list.png".into()), State::Waits);
    assert_eq!(other(|y| y.check = "pages".into()), State::Waits);
    assert_eq!(other(|y| y.key = "k2".into()), State::Waits);
}

#[test]
fn an_open_note_outweighs_an_early_yes() {
    let runs = [ci("r1", None, "k1")];
    let yes = [early("k1", &["r1"])];
    let review = judged(&runs, &yes, &[note("card.png")]);
    assert_eq!(review.state, State::NeedsChange);
    assert_eq!(review.pictures[0].standing, Standing::NeedsChange);
    assert!(!review.pictures[0].early);

    let mut elsewhere = note("list.png");
    elsewhere.also = vec!["card.png".into()];
    assert_eq!(
        judged(&runs, &yes, &[elsewhere]).state,
        State::NeedsChange,
        "a note on another picture that is on this one too"
    );
}

#[test]
fn a_yes_counts_only_when_each_run_showing_the_picture_took_what_was_seen() {
    // Two legs end with the same after; the second had another before, so the host did not
    // name it on the yes.
    let runs = [ci("r1", Some("one"), "k1"), ci("r2", Some("two"), "k1")];
    assert_eq!(
        judged(&runs, &[early("k1", &["r1", "r2"])], &[]).state,
        State::Approved
    );
    for counted in [["r1"], ["r2"]] {
        let review = judged(&runs, &[early("k1", &counted)], &[]);
        assert_eq!(review.state, State::Waits, "{counted:?}");
        assert_eq!(review.pictures[0].verdict, None, "{counted:?}");
    }

    // One that does not count for every run leaves the picture as it stands without it, also
    // that it changed since a person said another content looks right.
    let given = [Verdict {
        check: "screens".into(),
        picture: "card.png".into(),
        key: "k0".into(),
        by: "admin".into(),
        at: 4.0,
        run: "r1".into(),
        head: HEAD.into(),
    }];
    let with = |early: &[Early]| {
        review::review(HEAD, &runs, &Actions::default(), &given, early, &[], None).pictures
    };
    assert!(with(&[])[0].changed_since.is_some());
    assert_eq!(with(&[early("k1", &["r1"])]), with(&[]));
}

#[test]
fn a_verdict_given_on_ci_stands_before_an_early_one() {
    let given = Verdict {
        check: "screens".into(),
        picture: "card.png".into(),
        key: "k1".into(),
        by: "admin".into(),
        at: 4.0,
        run: "r1".into(),
        head: HEAD.into(),
    };
    let review = review::review(
        HEAD,
        &[ci("r1", None, "k1")],
        &Actions::default(),
        std::slice::from_ref(&given),
        &[early("k1", &["r1"])],
        &[],
        None,
    );
    assert_eq!(review.pictures[0].verdict, Some(given));
    assert!(!review.pictures[0].early);
}

#[test]
fn what_was_seen_is_the_same_only_when_all_of_it_is() {
    let files = |before: &'static str, after: &'static str| {
        move |path: &str| Some(if path == "before" { before } else { after }.to_owned())
    };
    let item = still(Change::Changed);
    let seen = Seen::of(&item, files("b1", "a1")).unwrap();
    assert_eq!(seen.key(), "a1");
    assert_eq!(Seen::of(&item, files("b1", "a1")), Some(seen.clone()));
    assert_ne!(
        Seen::of(&item, files("b2", "a1")),
        Some(seen.clone()),
        "another before"
    );
    assert_ne!(
        Seen::of(&item, files("b1", "a2")),
        Some(seen.clone()),
        "another after"
    );

    // The same files, but the page pointed elsewhere: a change it did not mark may be unseen.
    let unmarked = Item {
        comparison: Some(comparison(&[])),
        ..still(Change::Changed)
    };
    assert_ne!(Seen::of(&unmarked, files("b1", "a1")), Some(seen.clone()));

    // The page said another thing of it, or called it another screen.
    let said = Item {
        summary: "only smoothing".into(),
        ..still(Change::Changed)
    };
    assert_ne!(Seen::of(&said, files("b1", "a1")), Some(seen.clone()));
    let renamed = Item {
        parts: Some(Parts {
            screen: "checkout".into(),
            ..Parts::default()
        }),
        ..still(Change::Changed)
    };
    assert_ne!(Seen::of(&renamed, files("b1", "a1")), Some(seen.clone()));

    // A local run whose base failed calls every picture new: not what CI shows.
    let new = Seen::of(&still(Change::New), files("b1", "a1"));
    assert_ne!(new, Some(seen.clone()));
    assert_eq!(new.unwrap().before, None);
    assert_eq!(
        Seen::of(&still(Change::Gone), files("b1", "a1"))
            .unwrap()
            .key(),
        "gone:b1"
    );

    // It reads back as it was written, so what the host keeps equals what CI sends.
    let kept: Seen = serde_json::from_str(&serde_json::to_string(&seen).unwrap()).unwrap();
    assert_eq!(kept, seen);
}

#[test]
fn an_early_yes_is_never_about_what_is_uncertain() {
    let known = |_: &str| Some("sha".to_owned());
    for change in [Change::Same, Change::Timing, Change::Unreadable] {
        assert_eq!(Seen::of(&still(change), known), None, "{change:?}");
    }
    for kind in ["film", "text"] {
        let item = Item {
            kind: kind.into(),
            ..still(Change::Changed)
        };
        assert_eq!(Seen::of(&item, known), None, "{kind}");
    }
    let flaky = Item {
        flaky: true,
        ..still(Change::Changed)
    };
    assert_eq!(Seen::of(&flaky, known), None, "flaky");
    let uncompared = Item {
        comparison: None,
        ..still(Change::Changed)
    };
    assert_eq!(
        Seen::of(&uncompared, known),
        None,
        "changed, but not by how much"
    );
    let half = Item {
        before: None,
        ..still(Change::Changed)
    };
    assert_eq!(Seen::of(&half, known), None, "changed without its before");
    let missing = |path: &str| (path == "after").then(|| "sha".to_owned());
    assert_eq!(
        Seen::of(&still(Change::Changed), missing),
        None,
        "a file not in yet"
    );
}
