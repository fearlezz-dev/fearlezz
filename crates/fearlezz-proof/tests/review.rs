//! Where review of a head stands: which pictures wait for a verdict, whether its weakenings
//! wait for an admin's accept, and what a verdict follows from run to run.

use std::collections::BTreeMap;

use fearlezz_proof::asked;
use fearlezz_proof::events::{Run, RunCheck, RunState, Source, Turn};
use fearlezz_proof::floor::{Part, Weakening};
use fearlezz_proof::look::{Change, Item, Look};
use fearlezz_proof::media::{Comparison, Mark, Marks, Pair, Verdict as Likeness};
use fearlezz_proof::notes::{Note, NoteState, Region, Side};
use fearlezz_proof::review::{
    self, Accept, Actions, ActionsJob, AskKind, Attempt, LegJob, Merges, Merging, Missing, Review,
    Role, Standing, State, StuckCause, Verdict, Word,
};
use fearlezz_proof::{Check, Proof, Ran};

fn still(name: &str, change: Change) -> Item {
    Item {
        name: name.into(),
        kind: "still".into(),
        change,
        summary: String::new(),
        before: (change != Change::New).then(|| format!("looks/s/before/{name}")),
        after: (change != Change::Gone).then(|| format!("looks/s/after/{name}")),
        comparison: None,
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

fn pair(state: usize, px: usize) -> Pair {
    Pair {
        before: state,
        after: state,
        before_frame: 0,
        after_frame: 0,
        before_at: 0.0,
        after_at: 0.0,
        px,
        boxes: Vec::new(),
    }
}

fn film(changed: &[usize]) -> Item {
    Item {
        name: "checkout.webm".into(),
        kind: "film".into(),
        change: Change::Changed,
        summary: String::new(),
        before: Some("looks/s/before/checkout.webm".into()),
        after: Some("looks/s/after/checkout.webm".into()),
        comparison: Some(Comparison {
            verdict: Likeness::Changed,
            still: false,
            size_before: (640, 400),
            size_after: (640, 400),
            total_before: 3.0,
            total_after: 3.0,
            max_shift: 0.0,
            max_shift_at: None,
            tail: None,
            longer: None,
            marks_changed: false,
            timeline: Vec::new(),
            tint: None,
            parts: Vec::new(),
            spots: Vec::new(),
            states_before: 3,
            states_after: 3,
            moments: Vec::new(),
            pairs: (0..3)
                .map(|s| pair(s, if changed.contains(&s) { 100 } else { 0 }))
                .collect(),
        }),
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

/// The content key of every picture of a look, its files hashed to `sha`.
fn keys(items: &[Item], sha: &str) -> BTreeMap<String, String> {
    items
        .iter()
        .filter_map(|i| Some((i.name.clone(), review::key(i, |_| Some(sha.to_owned()))?)))
        .collect()
}

fn entry(id: &str, outcome: Ran) -> Check {
    Check {
        id: id.into(),
        platform: None,
        key: None,
        reused: None,
        on_main: None,
        proofs_read: None,
        run: "true".into(),
        stage: "working".into(),
        outcome,
        seconds: 1.0,
        exit_code: None,
        tests: None,
        cases: Vec::new(),
        skipped: Vec::new(),
        gone: None,
        findings: Vec::new(),
        findings_elsewhere: 0,
        output: None,
        failure: (outcome == Ran::Failed).then(|| fearlezz_proof::Item {
            what: "w".into(),
            why: "y".into(),
            fix: "f".into(),
        }),
        not_run: None,
        unstable: false,
        no_answer: false,
        scheduled: false,
        red: None,
        log: None,
    }
}

/// The review of `head` with no early yes on its work; `early.rs` tests those.
fn judged(
    head: &str,
    runs: &[(Run, Option<Proof>)],
    actions: &Actions,
    verdicts: &[Verdict],
    notes: &[Note],
    accept: Option<&Accept>,
) -> review::Review {
    review::review(head, runs, actions, verdicts, &[], notes, accept)
}

/// The turn of the proof workflow's run number `number`.
fn turn(number: u64) -> Turn {
    Turn {
        workflow: "owner/repo/.github/workflows/proof.yml".into(),
        number,
    }
}

/// A CI run of `head` whose check `screens` showed `items`, and its proof when done.
fn run(id: &str, head: &str, state: RunState, items: &[Item]) -> (Run, Option<Proof>) {
    let look = Look {
        check: "screens".into(),
        base_commit: "base".into(),
        base_result: "passed".into(),
        no_before: None,
        note: None,
        items: items.to_vec(),
        dir: std::path::PathBuf::default(),
    };
    let check = RunCheck {
        id: "screens".into(),
        started: Some(1.0),
        entry: Some(entry("screens", Ran::Passed)),
        keys: keys(items, id),
        since: BTreeMap::new(),
        look: Some(look.clone()),
    };
    let run = Run {
        id: id.into(),
        head: head.into(),
        base: "main".into(),
        source: Source::Ci {
            job: "proof".into(),
            run_url: None,
            run_id: 1,
            run_attempt: 1,
            runner_name: "runner".into(),
            leg: None,
            planned: Vec::new(),
            workflow: None,
            gate: false,
            turn: Some(turn(1)),
        },
        state,
        opened: 1.0,
        checks: vec![check],
        unshown: Vec::new(),
    };
    let proof = (state == RunState::Done).then(|| Proof {
        checks: vec![entry("screens", Ran::Passed)],
        looks: vec![look],
        ..Proof::new(head.into(), head.into(), "main".into())
    });
    (run, proof)
}

fn verdict(picture: &str, key: &str, head: &str) -> Verdict {
    Verdict {
        check: "screens".into(),
        picture: picture.into(),
        key: key.into(),
        by: "writer".into(),
        at: 5.0,
        run: "r0".into(),
        head: head.into(),
    }
}

#[test]
fn a_head_without_a_run_waits_for_ci() {
    let review = judged("aaa", &[], &Actions::default(), &[], &[], None);
    assert_eq!(review.state, State::Ci);
}

#[test]
fn a_head_without_ci_that_conflicts_with_its_base_says_so_until_ci_comes() {
    let conflicting = Actions {
        conflict: Some("main".into()),
        ..Actions::default()
    };
    let review = judged("aaaaaaaaa", &[], &conflicting, &[], &[], None);
    assert_eq!(review.state, State::Conflict);
    assert_eq!(review.conflict.as_deref(), Some("main"));
    assert_eq!(
        review.title(),
        "Merge conflict with main at aaaaaaa: rebase on main or merge it in"
    );
    assert!(review.summary().contains("no CI proves the head"));

    // CI that runs anyway (a push workflow, or an attempt GitHub started) says where the proof
    // stands; that it conflicts is still said beside it.
    let runs = [run("r1", "aaaaaaaaa", RunState::Running, &[])];
    let review = judged("aaaaaaaaa", &runs, &conflicting, &[], &[], None);
    assert_eq!(review.state, State::Running);
    assert_eq!(review.conflict.as_deref(), Some("main"));
    let attempted = Actions {
        attempts: vec![Attempt {
            run_id: 1,
            run_attempt: 1,
            ended: false,
            heard: None,
        }],
        ..conflicting
    };
    let review = judged("aaaaaaaaa", &[], &attempted, &[], &[], None);
    assert_eq!(review.state, State::Ci);
}

#[test]
fn a_proven_head_whose_base_moved_into_a_conflict_stays_approved_and_says_the_conflict() {
    let conflicting = Actions {
        conflict: Some("main".into()),
        ..Actions::default()
    };
    let runs = [run("r1", "aaaaaaaaa", RunState::Done, &[])];
    let clean = judged("aaaaaaaaa", &runs, &Actions::default(), &[], &[], None);
    let review = judged("aaaaaaaaa", &runs, &conflicting, &[], &[], None);
    assert_eq!(review.state, State::Approved, "what was approved stays so");
    assert_eq!(review.title(), clean.title());
    assert_eq!(review.conflict.as_deref(), Some("main"));
    assert_eq!(clean.conflict, None);
}

#[test]
fn a_running_run_of_the_head_is_running_and_another_heads_runs_do_not_count() {
    let runs = [
        run("r2", "bbb", RunState::Running, &[]),
        run("r1", "aaa", RunState::Done, &[]),
    ];
    assert_eq!(
        judged("bbb", &runs, &Actions::default(), &[], &[], None).state,
        State::Running
    );
    assert_eq!(
        judged("aaa", &runs, &Actions::default(), &[], &[], None).state,
        State::Approved
    );
}

#[test]
fn a_failed_proof_fails_the_review() {
    let (r, proof) = run("r1", "aaa", RunState::Done, &[]);
    let mut proof = proof.unwrap();
    proof.checks.push(entry("tests", Ran::Failed));
    let review = judged(
        "aaa",
        &[(r, Some(proof))],
        &Actions::default(),
        &[],
        &[],
        None,
    );
    assert_eq!(review.state, State::Failed);
}

#[test]
fn changed_new_and_gone_pictures_wait_and_flaky_and_unchanged_ones_do_not() {
    let mut flaky = still("menu.png", Change::Changed);
    flaky.flaky = true;
    let items = vec![
        still("card.png", Change::Changed),
        still("new.png", Change::New),
        still("gone.png", Change::Gone),
        still("same.png", Change::Same),
        flaky,
    ];
    let runs = [run("r1", "aaa", RunState::Done, &items)];
    let review = judged("aaa", &runs, &Actions::default(), &[], &[], None);
    assert_eq!(review.state, State::Waits);
    let waiting: Vec<&str> = review.waiting().map(|p| p.name.as_str()).collect();
    assert_eq!(waiting, ["card.png", "new.png", "gone.png"]);
}

#[test]
fn every_picture_looking_right_approves_the_head() {
    let runs = [run(
        "r1",
        "aaa",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    )];
    let key = runs[0].0.checks[0].keys["card.png"].clone();
    let review = judged(
        "aaa",
        &runs,
        &Actions::default(),
        &[verdict("card.png", &key, "aaa")],
        &[],
        None,
    );
    assert_eq!(review.state, State::Approved);
    assert_eq!(review.pictures[0].verdict.as_ref().unwrap().by, "writer");
    assert_eq!(review.title.read, "Everything looks right at aaa");
}

#[test]
fn an_approved_head_with_nothing_to_review_says_so_and_a_stored_review_gets_its_title() {
    let runs = [run("r1", "aaa", RunState::Done, &[])];
    let review = judged("aaa", &runs, &Actions::default(), &[], &[], None);
    assert_eq!(review.state, State::Approved);
    assert_eq!(review.title.read, "Proven at aaa, with nothing to review");
    assert_eq!(review.title.admin, review.title.read);
    // A review stored before the host sent its title reads without one, and gets it again.
    let mut stored = serde_json::to_value(&review).unwrap();
    stored.as_object_mut().unwrap().remove("title");
    let read: review::Review = serde_json::from_value(stored).unwrap();
    assert_eq!(read.title.read, "");
    assert_eq!(read.titled(), review);
}

#[test]
fn the_viewer_reads_as_the_host_answers_it() {
    use fearlezz_proof::review::{Role, Viewer};
    let signed = Viewer::Signed {
        login: "writer".into(),
        role: Role::Write,
    };
    assert_eq!(
        serde_json::to_value(&signed).unwrap(),
        serde_json::json!({"login": "writer", "role": "write"})
    );
    let out: Viewer = serde_json::from_value(serde_json::json!({"login": null})).unwrap();
    assert_eq!(out, Viewer::Out { login: () });
    for role in [Role::Less, Role::Write, Role::Admin] {
        assert_eq!(serde_json::to_value(role).unwrap(), role.word());
    }
}

#[test]
fn a_verdict_follows_the_pictures_content_across_heads() {
    // The same bytes at a later head keep the verdict; other bytes lose it.
    let same = run(
        "r1",
        "bbb",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let given = verdict("card.png", &same.0.checks[0].keys["card.png"], "aaa");
    let review = judged(
        "bbb",
        &[same],
        &Actions::default(),
        std::slice::from_ref(&given),
        &[],
        None,
    );
    assert_eq!(review.state, State::Approved);
    assert_eq!(review.pictures[0].verdict.as_ref().unwrap().head, "aaa");

    let other = run(
        "r2",
        "ccc",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let review = judged("ccc", &[other], &Actions::default(), &[given], &[], None);
    assert_eq!(review.state, State::Waits);
}

#[test]
fn a_file_whose_bytes_are_not_known_yet_has_no_key() {
    assert_eq!(
        review::key(&still("card.png", Change::Changed), |_| None),
        None
    );
}

#[test]
fn a_new_or_gone_film_is_keyed_by_its_bytes() {
    // Nothing compared it, so another recording is another film: its verdict never carries over.
    for change in [Change::New, Change::Gone] {
        let mut item = film(&[]);
        item.change = change;
        item.comparison = None;
        if change == Change::New {
            item.before = None;
        } else {
            item.after = None;
        }
        let a = review::key(&item, |_| Some("x".into())).unwrap();
        let b = review::key(&item, |_| Some("y".into())).unwrap();
        assert_ne!(a, b, "{change:?}: another recording");
        assert_eq!(
            review::key(&item, |_| None),
            None,
            "{change:?}: bytes not known yet"
        );
    }
}

fn gone(check: &str) -> Weakening {
    Weakening {
        part: Part::Check(check.into()),
        hows: vec!["it is gone".into()],
        was: None,
        now: None,
    }
}

fn accept(head: &str, weakened: &[Weakening]) -> Accept {
    Accept {
        head: head.into(),
        weakened: weakened.to_vec(),
        by: "admin".into(),
        at: 9.0,
    }
}

#[test]
fn a_weakening_fails_the_review_until_the_hosts_accept_covers_it() {
    let (r, proof) = run("r1", "aaa", RunState::Done, &[]);
    let mut proof = proof.unwrap();
    proof.weakened = vec![gone("tests")];
    let runs = [(r.clone(), Some(proof.clone()))];
    let review = judged("aaa", &runs, &Actions::default(), &[], &[], None);
    assert_eq!(review.state, State::Failed);
    assert_eq!(
        review.title(),
        "The proof of aaa failed: what it weakens waits for an admin's accept"
    );
    // The page shows the line its viewer can act on: an admin's accept is theirs to give.
    assert_eq!(review.title.read, review.title());
    assert_eq!(review.title.write, review.title());
    assert_eq!(
        review.title.admin,
        "The proof of aaa failed: what it weakens waits for your accept"
    );
    assert!(
        review.summary().contains("until an admin accepts it"),
        "{}",
        review.summary()
    );

    // The rerun's proof names the accept; the host holds it to its own.
    proof.accepted = Some(accept("aaa", &proof.weakened));
    let rerun = [(r, Some(proof))];
    let review = judged("aaa", &rerun, &Actions::default(), &[], &[], None);
    assert_eq!(
        review.state,
        State::Failed,
        "a proof's own word is not enough"
    );
    let given = accept("aaa", &[gone("tests")]);
    let review = judged("aaa", &rerun, &Actions::default(), &[], &[], Some(&given));
    assert_eq!(review.state, State::Approved);
    assert!(
        review.summary().contains("accepted by admin"),
        "{}",
        review.summary()
    );
    // An accept of other weakenings, or of another head, covers nothing here.
    let other = accept("aaa", &[gone("lint")]);
    let review = judged("aaa", &rerun, &Actions::default(), &[], &[], Some(&other));
    assert_eq!(review.state, State::Failed);
    assert!(review.accept.is_none());
    let elsewhere = accept("bbb", &[gone("tests")]);
    assert_eq!(
        judged(
            "aaa",
            &rerun,
            &Actions::default(),
            &[],
            &[],
            Some(&elsewhere)
        )
        .state,
        State::Failed
    );
}

#[test]
fn a_proof_holds_its_weakenings_unless_its_accept_covers_exactly_them_at_its_head() {
    let mut proof = Proof::new("aaa".into(), "aaa".into(), "main".into());
    proof.weakened = vec![gone("tests"), gone("lint")];
    assert_eq!(proof.blockers().len(), 2);
    proof.accepted = Some(accept("aaa", &[gone("lint"), gone("tests")]));
    assert!(proof.blockers().is_empty(), "in any order");
    proof.accepted = Some(accept("aaa", &[gone("tests")]));
    assert_eq!(proof.blockers().len(), 2, "fewer");
    proof.accepted = Some(accept("bbb", &[gone("tests"), gone("lint")]));
    assert_eq!(proof.blockers().len(), 2, "another head");
}

#[test]
fn a_failed_check_fails_the_review_even_without_its_reason() {
    let (r, proof) = run("r1", "aaa", RunState::Done, &[]);
    let mut proof = proof.unwrap();
    let mut failed = entry("tests", Ran::Passed);
    failed.outcome = Ran::Failed;
    proof.checks.push(failed);
    let review = judged(
        "aaa",
        &[(r, Some(proof))],
        &Actions::default(),
        &[],
        &[],
        None,
    );
    assert_eq!(review.state, State::Failed);
}

#[test]
fn a_cancelled_run_ends_the_review_without_a_proof_and_a_newer_run_counts() {
    let cancelled = run("r1", "aaa", RunState::Cancelled, &[]);
    let review = judged(
        "aaa",
        std::slice::from_ref(&cancelled),
        &Actions::default(),
        &[],
        &[],
        None,
    );
    assert_eq!(review.state, State::Cancelled);
    let again = run("r2", "aaa", RunState::Running, &[]);
    let review = judged(
        "aaa",
        &[again, cancelled],
        &Actions::default(),
        &[],
        &[],
        None,
    );
    assert_eq!(review.state, State::Running);
}

#[test]
fn the_summary_lists_what_waits() {
    let runs = [run(
        "r1",
        "aaa1234",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    )];
    let review = judged("aaa1234", &runs, &Actions::default(), &[], &[], None);
    assert_eq!(review.title(), "1 picture waits for a look at aaa1234");
    assert_eq!(review.title.read, "1 picture waits for a look at aaa1234");
    assert_eq!(
        review.title.write,
        "1 picture waits for your look at aaa1234"
    );
    assert_eq!(
        review.title.admin,
        "1 picture waits for your look at aaa1234"
    );
    assert!(
        review.summary().contains("`screens` card.png"),
        "{}",
        review.summary()
    );
}

fn note(picture: &str, words: &str, state: NoteState) -> Note {
    Note {
        id: format!("n-{words}"),
        check: "screens".into(),
        picture: picture.into(),
        run: "r0".into(),
        head: "aaa".into(),
        side: Side::After,
        region: Region {
            x: 0.1,
            y: 0.6,
            w: 0.3,
            h: 0.2,
        },
        time: None,
        words: words.into(),
        by: "writer".into(),
        at: 4.0,
        state,
        resolved_by: None,
        link: None,
        also: Vec::new(),
    }
}

#[test]
fn a_note_on_a_change_makes_every_picture_of_it_need_change_and_is_listed_once() {
    let runs = [run(
        "r1",
        "aaa1234",
        RunState::Done,
        &[
            still("card.png", Change::Changed),
            still("card-dark.png", Change::Changed),
            still("menu.png", Change::Changed),
        ],
    )];
    let mut on_change = note("card.png", "the accent is too loud", NoteState::Open);
    on_change.also = vec!["card-dark.png".into()];
    let review = judged(
        "aaa1234",
        &runs,
        &Actions::default(),
        &[],
        &[on_change],
        None,
    );
    let needs: Vec<&str> = review
        .standing(Standing::NeedsChange)
        .map(|p| p.name.as_str())
        .collect();
    assert_eq!(needs, ["card.png", "card-dark.png"]);
    assert_eq!(review.notes.len(), 1, "one note, not one per picture");
    assert_eq!(
        review.noted(),
        [("screens", "card.png"), ("screens", "card-dark.png")]
    );
    let summary = review.summary();
    assert!(
        summary.contains("`screens` card.png and 1 more showing the same change, after"),
        "{summary}"
    );
}

#[test]
fn an_open_note_makes_its_picture_need_change_and_the_summary_lists_the_notes() {
    let runs = [run(
        "r1",
        "aaa1234",
        RunState::Done,
        &[
            still("card.png", Change::Changed),
            still("menu.png", Change::Changed),
        ],
    )];
    let notes = [
        note(
            "card.png",
            "The button text is *cut* off @someone",
            NoteState::Open,
        ),
        note("card.png", "an old one", NoteState::Resolved),
    ];
    let review = judged("aaa1234", &runs, &Actions::default(), &[], &notes, None);
    assert_eq!(review.state, State::NeedsChange);
    assert_eq!(review.title(), "1 picture needs change at aaa1234");
    assert_eq!(review.notes.len(), 1, "only open notes wait");
    let waiting: Vec<&str> = review.waiting().map(|p| p.name.as_str()).collect();
    assert_eq!(
        waiting,
        ["menu.png"],
        "a picture with a note waits for no look"
    );
    let summary = review.summary();
    assert!(summary.contains("Pictures that need change"), "{summary}");
    assert!(summary.contains("`screens` card.png, after"), "{summary}");
    // A person's words never become markup or a mention.
    assert!(summary.contains(r"\*cut\*"), "{summary}");
    assert!(summary.contains(r"\@someone"), "{summary}");
    assert!(!summary.contains("an old one"), "{summary}");
}

/// `home.webm`, a changed film that varies by itself.
fn varying() -> Item {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fearlezz/tests/fixtures/compare/varies.json"
    );
    let cases: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    serde_json::from_value(cases["film"].clone()).unwrap()
}

/// What a person asked for never lapses because a later run found that the base varies there.
#[test]
fn an_open_note_holds_a_film_that_turns_out_to_vary_by_itself() {
    let runs = [run("r1", "aaa1234", RunState::Done, &[varying()])];
    let judge = |notes: &[Note]| judged("aaa1234", &runs, &Actions::default(), &[], notes, None);
    assert_eq!(
        judge(&[]).state,
        State::Approved,
        "it asks nobody by itself"
    );
    let review = judge(&[note("home.webm", "too fast", NoteState::Open)]);
    assert_eq!(review.state, State::NeedsChange);
    assert_eq!((review.notes.len(), review.pictures.len()), (1, 1));
    let review = judge(&[note("home.webm", "too fast", NoteState::Resolved)]);
    assert_eq!(review.state, State::Approved);
}

/// That nobody is asked is no yes, and what a person asked for on it still counts.
#[test]
fn a_part_linked_to_a_film_that_varies_by_itself_is_weak_and_not_shown_while_its_note_is_open() {
    let part = asked::Part {
        links: Vec::from_iter(asked::Link::parse("screens: home.webm")),
        ..asked::Part::new("the film plays to its end")
    };
    let stands = |film: Item, notes: &[Note]| {
        let (runs, actions) = (
            [run("r1", "aaa1234", RunState::Done, &[film])],
            Actions::default(),
        );
        let review = judged("aaa1234", &runs, &actions, &[], notes, None);
        let ci = review::evidence("aaa1234", &runs, &actions);
        let seen = asked::Seen {
            checks: &ci.checks,
            looks: &ci.looks,
            pictures: &review.pictures,
            pending: &ci.pending,
            lost: &ci.lost,
            going: false,
        };
        seen.part(&part).unwrap().standing
    };
    let noted = |state| [note("home.webm", "too fast", state)];
    assert_eq!(stands(varying(), &[]), asked::Standing::Weak);
    assert_eq!(
        stands(varying(), &noted(NoteState::Open)),
        asked::Standing::Nothing
    );
    assert_eq!(
        stands(varying(), &noted(NoteState::Resolved)),
        asked::Standing::Weak
    );
    // Without the evidence that it varies, the same film waits for a person.
    let unexplained = Item {
        varies: None,
        ..varying()
    };
    assert_eq!(stands(unexplained, &[]), asked::Standing::Waits);
}

#[test]
fn an_open_note_outweighs_looks_right_until_it_is_resolved() {
    let runs = [run(
        "r1",
        "aaa",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    )];
    let right = verdict("card.png", &runs[0].0.checks[0].keys["card.png"], "aaa");
    let open = [note("card.png", "too tight", NoteState::Open)];
    let review = judged(
        "aaa",
        &runs,
        &Actions::default(),
        std::slice::from_ref(&right),
        &open,
        None,
    );
    assert_eq!(review.state, State::NeedsChange);

    // Resolving the last note: the looks right verdict on its content holds again.
    let resolved = [note("card.png", "too tight", NoteState::Resolved)];
    let review = judged("aaa", &runs, &Actions::default(), &[right], &resolved, None);
    assert_eq!(review.state, State::Approved);
    // Without one, the picture is back to not looked at yet.
    let review = judged("aaa", &runs, &Actions::default(), &[], &resolved, None);
    assert_eq!(review.state, State::Waits);
    assert_eq!(review.waiting().count(), 1);
}

/// Which leg each run is, as the webhook named its job: `a*` the linux leg, `b*` the macos one.
fn two_legs() -> Actions {
    let legs = [
        ("a1", "proof (linux)"),
        ("a2", "proof (linux)"),
        ("b1", "proof (macos)"),
        ("b2", "proof (macos)"),
    ]
    .into_iter()
    .map(|(run, name)| (run.to_owned(), name.to_owned()))
    .collect();
    Actions {
        legs,
        ..Actions::default()
    }
}

#[test]
fn a_cancelled_rerun_of_a_leg_leaves_its_older_run_in_review() {
    let runs = [
        run("a2", "aaa", RunState::Cancelled, &[]),
        run("b1", "aaa", RunState::Done, &[]),
        run(
            "a1",
            "aaa",
            RunState::Done,
            &[still("card.png", Change::Changed)],
        ),
    ];
    let review = judged("aaa", &runs, &two_legs(), &[], &[], None);
    assert_eq!(review.state, State::Waits, "{review:#?}");
    let waiting: Vec<&str> = review.waiting().map(|p| p.name.as_str()).collect();
    assert_eq!(waiting, ["card.png"]);

    let (a1, proof) = run("a1", "aaa", RunState::Done, &[]);
    let mut proof = proof.unwrap();
    proof.checks.push(entry("tests", Ran::Failed));
    let runs = [
        run("a2", "aaa", RunState::Cancelled, &[]),
        run("b1", "aaa", RunState::Done, &[]),
        (a1, Some(proof)),
    ];
    let review = judged("aaa", &runs, &two_legs(), &[], &[], None);
    assert_eq!(review.state, State::Failed, "{review:#?}");
}

#[test]
fn a_leg_whose_every_run_ended_without_its_proof_keeps_the_review_from_approving() {
    let runs = [
        run("a1", "aaa", RunState::Cancelled, &[]),
        run("b1", "aaa", RunState::Done, &[]),
    ];
    let review = judged("aaa", &runs, &two_legs(), &[], &[], None);
    assert_eq!(review.state, State::Cancelled, "{review:#?}");
    assert_eq!(
        review.title(),
        "A CI job of aaa ended without its proof: run it again"
    );
}

/// A run of a split proof: leg `leg` of a plan of `planned`.
fn leg_run(id: &str, state: RunState, leg: &str, planned: &[&str]) -> (Run, Option<Proof>) {
    let (mut r, proof) = run(id, "aaa", state, &[]);
    if let Source::Ci {
        leg: l, planned: p, ..
    } = &mut r.source
    {
        *l = Some(leg.into());
        *p = planned.iter().map(|s| (*s).into()).collect();
    }
    (r, proof)
}

#[test]
fn a_split_proof_waits_for_every_planned_leg() {
    let plan = ["linux", "mac"];
    let one = [leg_run("r1", RunState::Done, "linux", &plan)];
    assert_eq!(
        judged("aaa", &one, &Actions::default(), &[], &[], None).state,
        State::Running
    );
    let both = [
        leg_run("r2", RunState::Done, "mac", &plan),
        leg_run("r1", RunState::Done, "linux", &plan),
    ];
    assert_eq!(
        judged("aaa", &both, &Actions::default(), &[], &[], None).state,
        State::Approved
    );
}

/// GitHub's word on the head's proof workflow attempts: `ended` completed, `going` not yet.
fn attempts(ended: &[(u64, u32)], going: &[(u64, u32)]) -> Actions {
    let attempt = |&(run_id, run_attempt): &(u64, u32), ended: bool| Attempt {
        run_id,
        run_attempt,
        ended,
        heard: Some(1000.0),
    };
    Actions {
        attempts: ended
            .iter()
            .map(|a| attempt(a, true))
            .chain(going.iter().map(|a| attempt(a, false)))
            .collect(),
        ..Actions::default()
    }
}

/// The same, with the jobs GitHub named in them.
fn with_jobs(actions: Actions, jobs: &[(u64, u64, u32, &str)]) -> Actions {
    Actions {
        jobs: jobs
            .iter()
            .map(|&(id, run_id, run_attempt, name)| ActionsJob {
                id,
                run_id,
                run_attempt,
                name: name.to_owned(),
                conclusion: None,
            })
            .collect(),
        ..actions
    }
}

/// `entry` in workflow run `id`, the `id`th of its workflow, attempt `attempt`.
fn in_workflow(entry: (Run, Option<Proof>), id: u64, attempt: u32) -> (Run, Option<Proof>) {
    let (mut run, proof) = entry;
    if let Source::Ci {
        run_id,
        run_attempt,
        turn: t,
        ..
    } = &mut run.source
    {
        *run_id = id;
        *run_attempt = attempt;
        *t = Some(turn(id));
    }
    (run, proof)
}

/// `entry` with another `turn`.
fn with_turn((mut run, proof): (Run, Option<Proof>), to: Option<Turn>) -> (Run, Option<Proof>) {
    if let Source::Ci { turn, .. } = &mut run.source {
        *turn = to;
    }
    (run, proof)
}

/// The runs of `runs` (newest first) whose weakenings may be accepted at `aaa`.
fn acceptable<'a>(runs: &'a [(Run, Option<Proof>)], legs: &Actions) -> Vec<&'a str> {
    runs.iter()
        .map(|(run, _)| run.id.as_str())
        .filter(|id| review::word_of(id, "aaa", runs, &legs.legs) == Word::Current)
        .collect()
}

/// `entry` weakening check `tests` in the ways `hows`, its config on the base reading `was`.
fn weakens((run, proof): (Run, Option<Proof>), was: &str, hows: &[&str]) -> (Run, Option<Proof>) {
    let mut proof = proof.unwrap();
    proof.weakened = vec![Weakening {
        was: Some(was.into()),
        hows: hows.iter().map(|how| (*how).into()).collect(),
        ..gone("tests")
    }];
    (run, Some(proof))
}

/// What the review of `runs` shows as the base's config of each weakening, and the run it says an
/// accept is of.
fn offered(runs: &[(Run, Option<Proof>)], legs: &Actions) -> (Vec<String>, Option<String>) {
    let review = judged("aaa", runs, legs, &[], &[], None);
    let was = review.weakened.iter().map(|w| w.was.clone().unwrap());
    (was.collect(), review.to_accept.clone())
}

/// The gate of the older of two workflow runs opens last, after the newer one ran the same leg
/// again. Its workflow run id is the higher one: ids say nothing about which is newer.
#[test]
fn a_late_gate_of_an_older_split_proof_never_has_the_word() {
    let legs = Actions::default();
    let one = ["linux"];
    let both = ["linux", "mac"];
    let old = |entry, attempt| {
        let entry = with_turn(in_workflow(entry, 9, attempt), Some(turn(1)));
        weakens(entry, "old", &["x"])
    };
    let new = |entry| weakens(in_workflow(entry, 2, 1), "new", &["x"]);
    let old_linux = || old(leg_run("old-linux", RunState::Done, "linux", &both), 1);
    let old_mac = || old(leg_run("old-mac", RunState::Done, "mac", &both), 1);
    let old_gate = || old(gate_run("old-gate", &both, 1, false), 1);
    let new_linux = || new(leg_run("new-linux", RunState::Done, "linux", &one));
    let new_gate = || new(gate_run("new-gate", &one, 1, false));
    let named = |id: &str| (vec!["new".to_owned()], Some(id.to_owned()));

    let waiting = [old_gate(), new_linux(), old_mac(), old_linux()];
    assert_eq!(acceptable(&waiting, &legs), ["new-linux"], "no newer gate");
    assert_eq!(
        offered(&waiting, &legs),
        named("new-linux"),
        "no newer gate"
    );
    let done = [new_gate(), old_gate(), new_linux(), old_mac(), old_linux()];
    assert_eq!(acceptable(&done, &legs), ["new-gate"], "the newer gate");
    assert_eq!(offered(&done, &legs), named("new-gate"), "the newer gate");
    // Also a gate or a leg the newer plan left out that opens after the newer gate.
    let late = [old_gate(), old_mac(), new_gate(), new_linux(), old_linux()];
    assert_eq!(acceptable(&late, &legs), ["new-gate"], "all of it late");
    assert_eq!(offered(&late, &legs), named("new-gate"), "all of it late");
    // Failed jobs run again prove the merge commit their workflow run began with.
    let rerun = [
        old(gate_run("old-gate2", &both, 2, false), 2),
        old(leg_run("old-linux2", RunState::Done, "linux", &both), 2),
        new_gate(),
        new_linux(),
        old_gate(),
        old_mac(),
        old_linux(),
    ];
    assert_eq!(acceptable(&rerun, &legs), ["new-gate"], "the old one again");
    assert_eq!(
        offered(&rerun, &legs),
        named("new-gate"),
        "the old one again"
    );
    // A newer workflow run that was cancelled replaces nothing.
    let mut stopped = [old_gate(), new_linux(), old_mac(), old_linux()];
    stopped[1].0.state = RunState::Cancelled;
    assert_eq!(acceptable(&stopped, &legs), ["old-gate"], "cancelled");
}

/// However the runs of two workflow runs opened, in the first attempt or a later one, only the
/// newer one is accepted: a runner that came late, or a job that never got one, says nothing.
#[test]
fn no_order_of_opening_gives_an_older_workflow_run_the_word() {
    let both = ["linux", "mac"];
    let round = |workflow: u64, attempts: [u32; 3]| {
        let [linux, mac, gate] = attempts;
        let id = |what: &str| format!("{workflow}-{what}");
        vec![
            in_workflow(gate_run(&id("gate"), &both, gate, false), workflow, gate),
            leg_run_of(&id("mac"), "mac", &both, workflow, mac),
            leg_run_of(&id("linux"), "linux", &both, workflow, linux),
        ]
    };
    let mut orders = 0;
    for attempts in [[1, 1, 1], [1, 2, 2], [2, 2, 2]] {
        for other in [[1, 1, 1], [1, 2, 2], [2, 2, 2]] {
            let (old, new) = (round(1, attempts), round(2, other));
            // Which of the six places the older one's three runs take.
            for places in (0..64_u32).filter(|places| places.count_ones() == 3) {
                let (mut old, mut new) = (old.iter(), new.iter());
                let runs: Vec<(Run, Option<Proof>)> = (0..6)
                    .filter_map(|at| {
                        let from = if (places >> at) & 1 == 1 {
                            &mut old
                        } else {
                            &mut new
                        };
                        from.next().cloned()
                    })
                    .collect();
                let may = acceptable(&runs, &Actions::default());
                assert_eq!(may, ["2-gate"], "{attempts:?} {other:?} {places:b}");
                orders += 1;
            }
        }
    }
    assert_eq!(orders, 180, "every order was tried");
}

/// The same for a proof that is not split: the older run's first runner came after the newer one's.
/// Review keeps the run that opened last, but only the newer one is accepted, and shown first.
#[test]
fn an_older_run_whose_first_runner_came_late_has_no_word() {
    let old = weakens(run("a1", "aaa", RunState::Done, &[]), "old", &["x"]);
    let new = in_workflow(run("a2", "aaa", RunState::Done, &[]), 2, 1);
    let new = weakens(new, "new", &["x"]);
    let named = (vec!["new".to_owned()], Some("a2".to_owned()));
    for (what, legs) in [("named", two_legs()), ("not named", Actions::default())] {
        let late = [old.clone(), new.clone()];
        assert_eq!(acceptable(&late, &legs), ["a2"], "{what}");
        assert_eq!(offered(&late, &legs), named, "{what}");
        let usual = [new.clone(), old.clone()];
        assert_eq!(acceptable(&usual, &legs), ["a2"], "{what}, in order");
    }
}

/// Run numbers count the runs of one workflow. Without one, as of a run from before the host kept
/// it, or of another workflow, nothing says which run is newer, so neither is accepted, whatever
/// their jobs are called: an accept is of the whole head. One that was cancelled does not compete.
#[test]
fn runs_whose_order_nothing_tells_are_not_accepted() {
    let other = Turn {
        workflow: "owner/repo/.github/workflows/other.yml".into(),
        number: 9,
    };
    for (what, to) in [
        ("no number", None),
        ("another workflow", Some(other)),
        ("the same number", Some(turn(2))),
    ] {
        let split = [
            in_workflow(gate_run("gate2", &["mac"], 1, false), 2, 1),
            with_turn(gate_run("gate1", &["mac"], 1, false), to.clone()),
        ];
        let whole = [
            in_workflow(run("a2", "aaa", RunState::Done, &[]), 2, 1),
            with_turn(run("a1", "aaa", RunState::Done, &[]), to.clone()),
        ];
        let renamed = [
            in_workflow(run("b1", "aaa", RunState::Done, &[]), 2, 1),
            with_turn(run("a1", "aaa", RunState::Done, &[]), to.clone()),
        ];
        let split_since = [
            in_workflow(gate_run("gate2", &["mac"], 1, false), 2, 1),
            with_turn(run("a1", "aaa", RunState::Done, &[]), to),
        ];
        // Review keeps the newest opened run of each job, so it shows both only of two jobs.
        let (one, two) = (&["new"][..], &["new", "old"][..]);
        for (runs, shown) in [
            (split, one),
            (whole, one),
            (renamed, two),
            (split_since, two),
        ] {
            for (run, _) in &runs {
                let word = review::word_of(&run.id, "aaa", &runs, &two_legs().legs);
                assert_eq!(word, Word::Unclear, "{what}: {}", run.id);
            }
            let [newer, older] = runs;
            let older = weakens(older, "old", &["x"]);
            let both = [weakens(newer.clone(), "new", &["y"]), older.clone()];
            let shown = shown.iter().map(|was| (*was).to_owned()).collect();
            assert_eq!(offered(&both, &two_legs()), (shown, None), "{what}");
            let mut cancelled = [newer, older];
            cancelled[0].0.state = RunState::Cancelled;
            let id = cancelled[1].0.id.as_str();
            assert_eq!(acceptable(&cancelled, &two_legs()), [id], "{what}");
        }
    }
}

#[test]
fn only_a_run_no_newer_one_replaced_may_be_accepted() {
    let done = |id: &str, workflow, attempt| {
        in_workflow(run(id, "aaa", RunState::Done, &[]), workflow, attempt)
    };
    let ended = |id: &str, state| in_workflow(run(id, "aaa", state, &[]), 2, 1);
    for (what, runs, may) in [
        (
            "done again",
            vec![done("a2", 2, 1), done("a1", 1, 1)],
            vec!["a2"],
        ),
        (
            "running again",
            vec![ended("a2", RunState::Running), done("a1", 1, 1)],
            vec!["a2"],
        ),
        (
            "cancelled again",
            vec![ended("a2", RunState::Cancelled), done("a1", 1, 1)],
            vec!["a1"],
        ),
        (
            "another leg of a matrix",
            vec![done("b1", 1, 1), done("a1", 1, 1)],
            vec!["b1", "a1"],
        ),
        (
            "a renamed job",
            vec![done("b1", 2, 1), done("a1", 1, 1)],
            vec!["b1"],
        ),
        (
            "a renamed job, the older run's runner late",
            vec![done("a1", 1, 1), done("b1", 2, 1)],
            vec!["b1"],
        ),
        (
            "a renamed job, cancelled",
            vec![
                in_workflow(run("b1", "aaa", RunState::Cancelled, &[]), 2, 1),
                done("a1", 1, 1),
            ],
            vec!["a1"],
        ),
        (
            "not named yet",
            vec![done("new", 1, 2), done("a1", 1, 1)],
            vec!["new"],
        ),
        (
            "never named",
            vec![done("a1", 1, 2), done("old", 1, 1)],
            vec!["a1"],
        ),
        (
            "siblings not named",
            vec![done("y", 1, 1), done("x", 1, 1)],
            vec!["y", "x"],
        ),
    ] {
        assert_eq!(acceptable(&runs, &two_legs()), may, "{what}");
    }

    // Neither a local run nor one of another commit takes a CI run's place, or may be accepted.
    let mut local = run("local", "aaa", RunState::Done, &[]);
    local.0.source = Source::Local {
        login: "dev".into(),
    };
    let runs = [
        local,
        run("a2", "bbb", RunState::Done, &[]),
        done("a1", 1, 1),
    ];
    assert_eq!(acceptable(&runs, &two_legs()), ["a1"], "other runs");
}

/// The base branch renamed the proof job or split it between two proofs of one commit. Review keeps
/// the older job's run and what it weakens, but only the newer workflow run may be accepted.
#[test]
fn a_job_renamed_or_split_since_is_shown_but_never_accepted() {
    let old = weakens(run("a1", "aaa", RunState::Done, &[]), "old", &["x"]);
    let renamed = || in_workflow(run("b1", "aaa", RunState::Done, &[]), 2, 1);
    let split = || in_workflow(gate_run("gate", &["mac"], 1, false), 2, 1);
    for newer in [renamed(), split()] {
        let id = newer.0.id.clone();
        let named = Some(id.clone());
        let nothing = [newer.clone(), old.clone()];
        assert_eq!(acceptable(&nothing, &two_legs()), [id.as_str()], "{id}");
        let shown = (vec!["old".to_owned()], None);
        assert_eq!(
            offered(&nothing, &two_legs()),
            shown,
            "{id} weakens nothing"
        );
        for (hows, shown) in [(&["x"][..], vec!["new"]), (&["y"], vec!["new", "old"])] {
            let shown: Vec<String> = shown.into_iter().map(str::to_owned).collect();
            let runs = [weakens(newer.clone(), "new", hows), old.clone()];
            assert_eq!(offered(&runs, &two_legs()), (shown, named.clone()), "{id}");
        }
    }
}

#[test]
fn a_split_proof_is_accepted_by_its_newest_plan() {
    let plan = ["linux", "mac"];
    let gate = |id: &str, workflow, attempt| {
        in_workflow(gate_run(id, &plan, attempt, false), workflow, attempt)
    };
    let older = [
        gate("gate1", 1, 1),
        leg_run_of("mac1", "mac", &plan, 1, 1),
        leg_run_of("linux1", "linux", &plan, 1, 1),
    ];
    let legs = Actions::default();
    let before = older.get(1..).unwrap_or_default();
    assert_eq!(acceptable(before, &legs), ["mac1", "linux1"], "no gate yet");
    let mut cancelled = older.clone();
    cancelled[0].0.state = RunState::Cancelled;
    assert_eq!(
        acceptable(&cancelled, &legs),
        ["mac1", "linux1"],
        "the gate was cancelled"
    );
    assert_eq!(acceptable(&older, &legs), ["gate1"], "one plan");

    let after = |newer: Vec<(Run, Option<Proof>)>| [newer, older.to_vec()].concat();
    let again = after(vec![leg_run_of("mac2", "mac", &plan, 1, 2)]);
    assert_eq!(
        acceptable(&again, &legs),
        ["mac2"],
        "its failed jobs run again"
    );
    let anew = after(vec![leg_run_of("linux2", "linux", &["linux"], 2, 1)]);
    assert_eq!(acceptable(&anew, &legs), ["linux2"], "another workflow run");
    let empty = after(vec![gate("gate2", 2, 1)]);
    assert_eq!(
        acceptable(&empty, &legs),
        ["gate2"],
        "a plan that needs no leg"
    );
}

/// The base branch can move between two proofs of one commit, so a leg the newer plan left out
/// may say the same weakening over another config: review shows the newest run's, which is the one
/// the host holds an accept to.
#[test]
fn one_weakening_two_live_runs_read_differently_is_shown_as_the_newest_reads_it() {
    let shown = |old: &[&str], new: &[&str]| {
        let runs = [
            in_workflow(run("a2", "aaa", RunState::Cancelled, &[]), 3, 1),
            weakens(
                in_workflow(run("b1", "aaa", RunState::Done, &[]), 2, 1),
                "new",
                new,
            ),
            weakens(run("a1", "aaa", RunState::Done, &[]), "old", old),
        ];
        offered(&runs, &two_legs()).0
    };
    assert_eq!(shown(&["x", "y"], &["y", "x"]), ["new"], "the same ways");
    assert_eq!(shown(&["x"], &["x", "y"]), ["new", "old"], "other ways");
}

/// A leg run `id` of workflow run `run_id`, attempt `attempt`.
fn leg_run_of(
    id: &str,
    leg: &str,
    planned: &[&str],
    run_id: u64,
    attempt: u32,
) -> (Run, Option<Proof>) {
    let (mut run, proof) = leg_run(id, RunState::Done, leg, planned);
    if let Source::Ci {
        run_id: r,
        run_attempt: a,
        turn: t,
        ..
    } = &mut run.source
    {
        *r = run_id;
        *a = attempt;
        *t = Some(turn(run_id));
    }
    (run, proof)
}

fn unopened(leg: &str, job: Option<(u64, &str)>) -> Missing {
    Missing::Unopened {
        leg: leg.into(),
        job: job.map(|(id, name)| LegJob {
            id,
            name: name.into(),
        }),
    }
}

/// A planned leg whose job never opened a run, once its workflow run attempt ended, is a leg
/// without its proof, named with its job.
#[test]
fn a_planned_leg_that_never_opened_ends_with_its_attempt() {
    let plan = ["linux", "mac"];
    let one = [leg_run("r1", RunState::Done, "linux", &plan)];
    let ended = with_jobs(
        attempts(&[(1, 1)], &[]),
        &[
            (11, 1, 1, "leg linux"),
            (12, 1, 1, "leg mac"),
            (13, 1, 1, "proof"),
        ],
    );
    let review = judged("aaa", &one, &ended, &[], &[], None);
    assert_eq!(review.state, State::Cancelled);
    assert_eq!(review.missing, [unopened("mac", Some((12, "leg mac")))]);
    assert_eq!(
        review.title(),
        "leg mac of aaa never reached the host: re-run job \"leg mac\""
    );
    assert!(
        review
            .summary()
            .contains("- `mac`, job \"leg mac\": never reached the host"),
        "{}",
        review.summary()
    );
    // Another workflow run's attempt ending leaves this one's legs to come.
    let other = attempts(&[(2, 1)], &[]);
    assert_eq!(
        judged("aaa", &one, &other, &[], &[], None).state,
        State::Running
    );
    // Without one job of the attempt that names it, the leg is still named.
    let review = judged("aaa", &one, &attempts(&[(1, 1)], &[]), &[], &[], None);
    assert_eq!(
        review.title(),
        "leg mac of aaa never reached the host: re-run its job"
    );
}

/// An attempt that ended cancelled or skipped while another run or attempt of the head is
/// still going loses nothing yet: the review waits for what is going.
#[test]
fn nothing_is_lost_while_another_attempt_of_the_head_runs() {
    let one = [leg_run("r1", RunState::Done, "linux", &["linux", "mac"])];
    let review = judged("aaa", &one, &attempts(&[(1, 1)], &[(2, 1)]), &[], &[], None);
    assert_eq!(review.state, State::Running);
    assert!(review.missing.is_empty(), "{review:#?}");
    // With no run of the head at all, the head still waits for CI.
    let review = judged("aaa", &[], &attempts(&[(1, 1)], &[(2, 1)]), &[], &[], None);
    assert_eq!(review.state, State::Ci);
}

/// An attempt GitHub never said completed has ended once a newer attempt of its workflow run
/// is known, since GitHub runs a workflow again only once its attempt ended: an attempt that
/// waited for a person to approve it is said only `requested`, and approving it runs the next
/// attempt. While it is the newest, the head waits for CI.
#[test]
fn an_attempt_a_newer_one_of_its_workflow_run_replaced_has_ended() {
    let review = judged("aaa", &[], &attempts(&[], &[(1, 1)]), &[], &[], None);
    assert_eq!(review.state, State::Ci, "{review:#?}");

    let both = [
        leg_run_of("r1", "linux", &["linux", "mac"], 1, 2),
        leg_run_of("r2", "mac", &["linux", "mac"], 1, 2),
    ];
    let review = judged(
        "aaa",
        &both,
        &attempts(&[(1, 2)], &[(1, 1)]),
        &[],
        &[],
        None,
    );
    assert_eq!(review.state, State::Approved, "{review:#?}");
}

/// Several legs that never reached the host are each named, with their jobs.
#[test]
fn several_missing_legs_are_each_named() {
    let one = [leg_run(
        "r1",
        RunState::Done,
        "linux",
        &["linux", "mac", "win"],
    )];
    let actions = with_jobs(
        attempts(&[(1, 1)], &[]),
        &[(12, 1, 1, "leg mac"), (13, 1, 1, "leg win")],
    );
    let review = judged("aaa", &one, &actions, &[], &[], None);
    assert_eq!(
        review.missing,
        [
            unopened("mac", Some((12, "leg mac"))),
            unopened("win", Some((13, "leg win")))
        ]
    );
    assert_eq!(
        review.title(),
        "legs mac, win of aaa never reached the host: re-run jobs \"leg mac\", \"leg win\""
    );
}

/// A leg whose every run ended without done is in the same list, with its job, beside a leg
/// that never opened.
#[test]
fn a_cancelled_leg_and_a_leg_that_never_opened_are_both_missing() {
    let (mut cancelled, _) = leg_run("r1", RunState::Cancelled, "linux", &["linux", "mac"]);
    cancelled.state = RunState::Cancelled;
    let runs = [(cancelled, None)];
    let actions = with_jobs(
        attempts(&[(1, 1)], &[]),
        &[(11, 1, 1, "leg linux"), (12, 1, 1, "leg mac")],
    );
    let review = judged("aaa", &runs, &actions, &[], &[], None);
    assert_eq!(review.state, State::Cancelled);
    assert_eq!(
        review.missing,
        [
            Missing::Ended {
                leg: Some("linux".into()),
                job: Some(LegJob {
                    id: 11,
                    name: "leg linux".into()
                }),
            },
            unopened("mac", Some((12, "leg mac"))),
        ]
    );
    assert_eq!(
        review.title(),
        "leg mac of aaa never reached the host: re-run job \"leg mac\""
    );
    let summary = review.summary();
    assert!(
        summary.contains("- `linux`, job \"leg linux\": ended without its proof"),
        "{summary}"
    );
    assert!(!summary.contains("runs it again"), "{summary}");
}

/// A head no run of reached the host waits for CI until an attempt of the proof workflow ends
/// for it, with nothing else of it going.
#[test]
fn a_proof_workflow_that_ended_without_a_run_cancels_the_review() {
    assert_eq!(
        judged("aaa", &[], &Actions::default(), &[], &[], None).state,
        State::Ci
    );
    let review = judged(
        "aaa",
        &[],
        &attempts(&[(8, 1), (8, 2)], &[]),
        &[],
        &[],
        None,
    );
    assert_eq!(review.state, State::Cancelled);
    assert_eq!(
        review.missing,
        [Missing::Workflow {
            run_id: 8,
            run_attempt: 2
        }]
    );
    assert_eq!(
        review.title(),
        "The proof workflow of aaa ended without reaching the host: re-run it"
    );
    // A run of the head that reached the host, in any attempt, is judged instead.
    let runs = [run("r1", "aaa", RunState::Done, &[])];
    let review = judged("aaa", &runs, &attempts(&[(8, 1)], &[]), &[], &[], None);
    assert_eq!(review.state, State::Approved);
    assert!(review.missing.is_empty(), "{review:#?}");
}

/// The gate's run of attempt `attempt` of workflow run 1, done, as the host keeps it after done:
/// every check of its proof is a check of the run. It names the plan of its attempt, and its
/// proof fails when `passed` is false (the checks of a leg it never got are not proven).
fn gate_run(id: &str, planned: &[&str], attempt: u32, passed: bool) -> (Run, Option<Proof>) {
    let (mut run, _) = run(id, "aaa", RunState::Done, &[]);
    if let Source::Ci {
        run_attempt,
        planned: p,
        gate,
        ..
    } = &mut run.source
    {
        *run_attempt = attempt;
        *p = planned.iter().map(|s| (*s).into()).collect();
        *gate = true;
    }
    let outcome = if passed { Ran::Passed } else { Ran::Failed };
    let proof = Proof {
        checks: vec![entry("screens", outcome)],
        ..Proof::new("aaa".into(), "aaa".into(), "main".into())
    };
    (run, Some(proof))
}

/// The gate of a split proof whose plan needed no leg reports a run of its own, with no
/// pictures: it proves the head.
#[test]
fn a_gate_with_nothing_to_run_proves_the_head() {
    let review = judged(
        "aaa",
        &[gate_run("g1", &[], 1, true)],
        &attempts(&[(1, 1)], &[]),
        &[],
        &[],
        None,
    );
    assert_eq!(review.state, State::Approved);
    assert_eq!(review.title(), "Proven at aaa, with nothing to review");
}

/// The gate's run fails for a leg that never reached the host, since it cannot prove that
/// leg's checks: the review names the leg to run again, not the gate. A gate that fails with
/// every leg there fails the review.
#[test]
fn a_gate_failing_for_a_missing_leg_leaves_the_leg_named() {
    let runs = [
        gate_run("g1", &["linux", "mac"], 1, false),
        leg_run("r1", RunState::Done, "linux", &["linux", "mac"]),
    ];
    let review = judged("aaa", &runs, &attempts(&[(1, 1)], &[]), &[], &[], None);
    assert_eq!(review.state, State::Cancelled, "{review:#?}");
    assert_eq!(
        review.title(),
        "leg mac of aaa never reached the host: re-run its job"
    );
    let runs = [
        gate_run("g1", &["linux"], 1, false),
        leg_run("r1", RunState::Done, "linux", &["linux"]),
    ];
    let review = judged("aaa", &runs, &attempts(&[(1, 1)], &[]), &[], &[], None);
    assert_eq!(review.state, State::Failed);
}

/// Running every job again plans anew: when the new attempt's plan reuses every pass, only its
/// gate runs, and its empty plan replaces the plan that left a leg missing.
#[test]
fn a_rerun_whose_gate_plans_nothing_proves_the_head() {
    let runs = [
        gate_run("g2", &[], 2, true),
        gate_run("g1", &["linux", "mac"], 1, false),
        leg_run("r1", RunState::Done, "linux", &["linux", "mac"]),
    ];
    let review = judged(
        "aaa",
        &runs,
        &attempts(&[(1, 1), (1, 2)], &[]),
        &[],
        &[],
        None,
    );
    assert_eq!(review.state, State::Approved, "{review:#?}");
    assert!(review.missing.is_empty(), "{review:#?}");
}

/// A project without platforms has one leg, `proof`, beside the gate job `proof`: the leg's
/// job is `leg proof`, not the gate.
#[test]
fn the_leg_proof_is_matched_to_its_leg_job_not_the_gate() {
    let runs = [gate_run("g1", &["proof"], 1, false)];
    let actions = with_jobs(
        attempts(&[(1, 1)], &[]),
        &[
            (10, 1, 1, "plan"),
            (11, 1, 1, "leg proof"),
            (12, 1, 1, "proof"),
        ],
    );
    let review = judged("aaa", &runs, &actions, &[], &[], None);
    assert_eq!(review.missing, [unopened("proof", Some((11, "leg proof")))]);
    assert_eq!(
        review.title(),
        "leg proof of aaa never reached the host: re-run job \"leg proof\""
    );
}

/// The newest attempt of a workflow run plans its legs: running every job again plans anew,
/// and may leave out a leg whose pass it reuses from the base commit.
#[test]
fn a_newer_attempt_plans_the_legs_of_its_workflow_run() {
    let first_ended = attempts(&[(1, 1), (1, 2)], &[]);
    let runs = [
        leg_run_of("r2", "linux", &["linux"], 1, 2),
        leg_run_of("r1", "linux", &["linux", "mac"], 1, 1),
    ];
    assert_eq!(
        judged("aaa", &runs, &first_ended, &[], &[], None).state,
        State::Approved
    );
    // Attempt 2 planned both again: its linux run opened, its mac run is still to come.
    let runs = [
        leg_run_of("r2", "linux", &["linux", "mac"], 1, 2),
        leg_run_of("r1", "linux", &["linux", "mac"], 1, 1),
    ];
    assert_eq!(
        judged("aaa", &runs, &attempts(&[(1, 1)], &[]), &[], &[], None).state,
        State::Running
    );
}

/// Two workflow runs of the head each plan legs: a leg one of them still runs is to come, even
/// when the other ended without it.
#[test]
fn a_leg_waits_while_any_workflow_run_that_planned_it_runs() {
    let runs = [
        leg_run_of("r2", "linux", &["linux", "mac"], 2, 1),
        leg_run_of("r1", "linux", &["linux", "mac"], 1, 1),
    ];
    assert_eq!(
        judged("aaa", &runs, &attempts(&[(1, 1)], &[]), &[], &[], None).state,
        State::Running
    );
    assert_eq!(
        judged(
            "aaa",
            &runs,
            &attempts(&[(1, 1), (2, 1)], &[]),
            &[],
            &[],
            None
        )
        .state,
        State::Cancelled
    );
}

#[test]
fn a_leg_the_run_names_replaces_its_older_run_without_a_job_name() {
    // The newer run of leg linux failed; GitHub has named neither job yet.
    let (newer, proof) = leg_run("r2", RunState::Done, "linux", &["linux"]);
    let mut proof = proof.unwrap();
    proof.checks.push(entry("tests", Ran::Failed));
    let runs = [
        (newer, Some(proof)),
        leg_run("r1", RunState::Done, "linux", &["linux"]),
    ];
    assert_eq!(
        judged("aaa", &runs, &Actions::default(), &[], &[], None).state,
        State::Failed
    );
    let (newer, proof) = leg_run("r3", RunState::Done, "linux", &["linux"]);
    let (older, mut failed) = leg_run("r1", RunState::Done, "linux", &["linux"]);
    failed
        .as_mut()
        .unwrap()
        .checks
        .push(entry("tests", Ran::Failed));
    let runs = [(newer, proof), (older, failed)];
    assert_eq!(
        judged("aaa", &runs, &Actions::default(), &[], &[], None).state,
        State::Approved
    );
}

#[test]
fn the_review_names_the_preview_its_proof_deployed() {
    let (r, proof) = run("r1", "aaa", RunState::Done, &[]);
    let mut proof = proof.unwrap();
    proof.preview = Some("https://feat-site.example.dev/".into());
    let review = judged(
        "aaa",
        &[(r, Some(proof))],
        &Actions::default(),
        &[],
        &[],
        None,
    );
    assert_eq!(
        review.preview.as_deref(),
        Some("https://feat-site.example.dev/")
    );
    let none = judged(
        "aaa",
        &[run("r1", "aaa", RunState::Done, &[])],
        &Actions::default(),
        &[],
        &[],
        None,
    );
    assert_eq!(none.preview, None);
}

#[test]
fn a_preview_that_is_no_plain_web_address_is_left_out() {
    for bad in [
        "javascript:alert(1)",
        "data:text/html,hi",
        "https://x.example.dev/\n@team",
        "https://x.example.dev/ [click](https://evil.example)",
        "https://",
    ] {
        let (r, proof) = run("r1", "aaa", RunState::Done, &[]);
        let mut proof = proof.unwrap();
        proof.preview = Some(bad.into());
        let review = judged(
            "aaa",
            &[(r, Some(proof))],
            &Actions::default(),
            &[],
            &[],
            None,
        );
        assert_eq!(review.preview, None, "{bad}");
    }
}

#[test]
fn a_picture_that_changed_since_it_looked_right_waits_and_says_so() {
    let before = run(
        "r0",
        "aaa",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let given = verdict("card.png", &before.0.checks[0].keys["card.png"], "aaa");
    let now = run(
        "r1",
        "bbb",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let review = judged(
        "bbb",
        &[now, before],
        &Actions::default(),
        std::slice::from_ref(&given),
        &[],
        None,
    );
    assert_eq!(
        review.state,
        State::Waits,
        "other content waits for a look again"
    );
    let since = review.pictures[0]
        .changed_since
        .as_ref()
        .expect("it says it changed");
    assert_eq!(
        since.verdict.as_ref(),
        Some(&given),
        "since the looks right on its old content"
    );
    assert!(since.notes.is_empty(), "no note: {since:?}");
    assert!(
        review
            .summary()
            .contains("- `screens` card.png, changed since writer said it looks right"),
        "{}",
        review.summary()
    );
}

#[test]
fn a_picture_that_looks_right_now_has_not_changed_since() {
    let now = run(
        "r1",
        "bbb",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let old = verdict("card.png", "still:old:old", "aaa");
    let given = verdict("card.png", &now.0.checks[0].keys["card.png"], "bbb");
    let review = judged("bbb", &[now], &Actions::default(), &[old, given], &[], None);
    assert_eq!(review.state, State::Approved);
    assert_eq!(
        review.pictures[0].changed_since, None,
        "its content has a verdict"
    );
}

#[test]
fn an_open_note_on_older_content_says_the_picture_changed_since() {
    let before = run(
        "r0",
        "aaa",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let now = run(
        "r1",
        "bbb",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let older = note("card.png", "made on r0", NoteState::Open);
    let current = Note {
        run: "r1".into(),
        head: "bbb".into(),
        ..note("card.png", "made on r1", NoteState::Open)
    };
    let review = judged(
        "bbb",
        &[now, before],
        &Actions::default(),
        &[],
        &[older.clone(), current],
        None,
    );
    assert_eq!(
        review.state,
        State::NeedsChange,
        "a note holds until resolved"
    );
    let since = review.pictures[0]
        .changed_since
        .as_ref()
        .expect("it says it changed");
    assert_eq!(
        since.notes,
        vec![older.id.clone()],
        "only the note on other content"
    );
    assert!(
        review
            .summary()
            .contains("- `screens` card.png, changed since its note"),
        "{}",
        review.summary()
    );
}

#[test]
fn a_picture_with_an_open_note_is_said_to_need_change_and_not_to_look_right_again() {
    let shows = |id: &str, head: &str| {
        let card = still("card.png", Change::Changed);
        run(id, head, RunState::Done, &[card])
    };
    let (now, before) = (shows("r1", "bbb"), shows("r0", "aaa"));
    let given = verdict("card.png", &before.0.checks[0].keys["card.png"], "aaa");
    let on_now = Note {
        run: "r1".into(),
        head: "bbb".into(),
        ..note("card.png", "too low", NoteState::Open)
    };
    let of = |notes: &[Note]| {
        let runs = [now.clone(), before.clone()];
        let given = std::slice::from_ref(&given);
        judged("bbb", &runs, &Actions::default(), given, notes, None)
    };
    let review = of(std::slice::from_ref(&on_now));
    let summary = review.summary();
    assert_eq!(review.state, State::NeedsChange, "the note holds");
    assert_eq!(review.noted().len(), 1, "one needs change");
    assert!(
        summary.contains("Pictures that need change, by their open notes:"),
        "{summary}"
    );
    assert!(!summary.contains("to look at again"), "{summary}");
    assert!(
        review.pictures[0].changed_since.is_some(),
        "what was said of it before stays"
    );
    // A note made before it changed is to be looked at again, and still needs change.
    let older = note("card.png", "too low", NoteState::Open);
    let summary = of(&[older]).summary();
    assert!(
        summary.contains("- `screens` card.png, changed since its note"),
        "{summary}"
    );
    assert!(summary.contains("by their open notes:"), "{summary}");
}

#[test]
fn a_note_whose_run_is_not_known_says_nothing_about_change() {
    let now = run(
        "r1",
        "bbb",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let review = judged(
        "bbb",
        &[now],
        &Actions::default(),
        &[],
        &[note("card.png", "made on r0", NoteState::Open)],
        None,
    );
    assert_eq!(
        review.pictures[0].changed_since, None,
        "nothing known to compare with"
    );
}

/// Run `r` with its check's comparison of picture `name` now with the picture of key `then`.
fn found(mut r: (Run, Option<Proof>), name: &str, then: &str, same: bool) -> (Run, Option<Proof>) {
    r.0.checks[0]
        .since
        .entry(name.into())
        .or_default()
        .insert(then.into(), same);
    r
}

#[test]
fn a_pictures_key_is_its_own_file_so_another_base_keeps_it() {
    let mut other_base = still("card.png", Change::Changed);
    other_base.before = Some("looks/s/before/other.png".into());
    let sha = |path: &str| Some(format!("sha of {path}"));
    assert_eq!(
        review::key(&still("card.png", Change::Changed), sha),
        review::key(&other_base, sha)
    );
    assert_eq!(
        review::key(&still("card.png", Change::Changed), sha).as_deref(),
        Some("sha of looks/s/after/card.png")
    );
    assert_eq!(
        review::key(&still("card.png", Change::Gone), sha).as_deref(),
        Some("gone:sha of looks/s/before/card.png"),
        "a gone picture is the one it was"
    );
}

#[test]
fn a_picture_its_run_found_the_same_as_the_one_that_looked_right_keeps_its_verdict() {
    let before = run(
        "r0",
        "aaa",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let then = before.0.checks[0].keys["card.png"].clone();
    let given = verdict("card.png", &then, "aaa");
    let now = found(
        run(
            "r1",
            "bbb",
            RunState::Done,
            &[still("card.png", Change::Changed)],
        ),
        "card.png",
        &then,
        true,
    );
    let review = judged(
        "bbb",
        &[now, before],
        &Actions::default(),
        std::slice::from_ref(&given),
        &[],
        None,
    );
    assert_eq!(review.state, State::Approved, "{:?}", review.pictures);
    assert_eq!(review.pictures[0].verdict.as_ref(), Some(&given));
    assert_eq!(review.pictures[0].changed_since, None);
}

#[test]
fn a_picture_its_run_found_changed_since_it_looked_right_waits() {
    let before = run(
        "r0",
        "aaa",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let then = before.0.checks[0].keys["card.png"].clone();
    let given = verdict("card.png", &then, "aaa");
    let now = found(
        run(
            "r1",
            "bbb",
            RunState::Done,
            &[still("card.png", Change::Changed)],
        ),
        "card.png",
        &then,
        false,
    );
    let review = judged(
        "bbb",
        &[now, before],
        &Actions::default(),
        std::slice::from_ref(&given),
        &[],
        None,
    );
    assert_eq!(review.state, State::Waits);
    assert_eq!(
        review.pictures[0]
            .changed_since
            .as_ref()
            .and_then(|c| c.verdict.as_ref()),
        Some(&given)
    );
}

#[test]
fn an_open_note_on_a_picture_its_run_found_the_same_is_no_change_since() {
    let before = run(
        "r0",
        "aaa",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let then = before.0.checks[0].keys["card.png"].clone();
    let now = found(
        run(
            "r1",
            "bbb",
            RunState::Done,
            &[still("card.png", Change::Changed)],
        ),
        "card.png",
        &then,
        true,
    );
    let review = judged(
        "bbb",
        &[now, before],
        &Actions::default(),
        &[],
        &[note("card.png", "made on r0", NoteState::Open)],
        None,
    );
    assert_eq!(review.state, State::NeedsChange);
    assert_eq!(review.pictures[0].changed_since, None);
}

#[test]
fn a_run_compares_each_picture_with_the_ones_a_person_said_something_about() {
    let r0 = run(
        "r0",
        "aaa",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let r1 = run(
        "r1",
        "bbb",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let (k0, k1) = (
        r0.0.checks[0].keys["card.png"].clone(),
        r1.0.checks[0].keys["card.png"].clone(),
    );
    let older = Verdict {
        at: 1.0,
        ..verdict("card.png", "an older look", "aaa")
    };
    let newest = Verdict {
        at: 9.0,
        ..verdict("card.png", &k1, "bbb")
    };
    let open = note("card.png", "made on r0", NoteState::Open);
    let resolved = Note {
        run: "r1".into(),
        ..note("card.png", "resolved", NoteState::Resolved)
    };
    let approved = review::approved(&[r1, r0], &[older, newest], &[open, resolved]);
    let card: Vec<&str> = approved["screens"]["card.png"]
        .keys()
        .map(String::as_str)
        .collect();
    let mut want = vec![k0.as_str(), k1.as_str()];
    want.sort_unstable();
    assert_eq!(
        card, want,
        "the newest looks right and the open note's picture, not older looks or resolved notes"
    );
}

#[test]
fn an_approved_film_carries_the_marks_its_run_said() {
    // A run compares its film with the approved one timed from both films' marks, so the
    // approved key comes with the marks of the run the person looked at.
    let marks = Marks {
        marks: vec![Mark {
            name: "loaded".into(),
            at: 0.4,
            hidden: false,
        }],
        spans: Vec::new(),
    };
    let r0 = run(
        "r0",
        "aaa1234",
        RunState::Done,
        &[Item {
            marks: Some(marks.clone()),
            ..film(&[1])
        }],
    );
    let key = r0.0.checks[0].keys["checkout.webm"].clone();
    let approved = review::approved(&[r0], &[verdict("checkout.webm", &key, "aaa1234")], &[]);
    assert_eq!(approved["screens"]["checkout.webm"][&key], Some(marks));
}

#[test]
fn an_open_note_on_a_picture_the_head_does_not_show_lapses() {
    // Its picture was renamed or removed: nothing on the page shows it, so it holds nothing.
    let runs = [run(
        "r1",
        "aaa1234",
        RunState::Done,
        &[still("card/light.png", Change::Changed)],
    )];
    let notes = [note("card.png", "the old name", NoteState::Open)];
    let key = runs[0].0.checks[0].keys["card/light.png"].clone();
    let verdicts = [verdict("card/light.png", &key, "aaa1234")];
    let review = judged(
        "aaa1234",
        &runs,
        &Actions::default(),
        &verdicts,
        &notes,
        None,
    );
    assert_eq!(review.state, State::Approved, "{review:#?}");
    assert!(review.notes.is_empty(), "{review:#?}");
}

/// A CI run like [`run`] whose check `screens` read inputs hashed to `inputs`.
fn run_on(id: &str, head: &str, inputs: &str, items: &[Item]) -> (Run, Option<Proof>) {
    let (mut run, proof) = run(id, head, RunState::Done, items);
    if let Some(entry) = run.checks[0].entry.as_mut() {
        entry.key = Some(inputs.into());
    }
    (run, proof)
}

#[test]
fn a_verdict_holds_on_the_same_inputs_and_marks_a_picture_that_differs_unstable() {
    // Two runs of the same code record the film a little differently: the check read the
    // same inputs, so nothing the change did can have made it differ.
    let before = run_on("r0", "aaa", "inputs", &[still("card.png", Change::Changed)]);
    let given = verdict("card.png", &before.0.checks[0].keys["card.png"], "aaa");
    let now = run_on("r1", "bbb", "inputs", &[still("card.png", Change::Changed)]);
    let review = judged(
        "bbb",
        &[now, before],
        &Actions::default(),
        std::slice::from_ref(&given),
        &[],
        None,
    );
    assert_eq!(review.state, State::Approved, "{review:?}");
    let picture = &review.pictures[0];
    assert_eq!(picture.verdict.as_ref(), Some(&given));
    assert!(picture.unstable, "same inputs, other picture: {picture:?}");
    assert_eq!(picture.changed_since, None, "{picture:?}");
}

#[test]
fn a_verdict_on_the_same_picture_is_not_unstable() {
    let before = run_on("r0", "aaa", "inputs", &[still("card.png", Change::Changed)]);
    let given = verdict("card.png", &before.0.checks[0].keys["card.png"], "aaa");
    let review = judged("aaa", &[before], &Actions::default(), &[given], &[], None);
    assert_eq!(review.state, State::Approved);
    assert!(!review.pictures[0].unstable, "{:?}", review.pictures[0]);
}

#[test]
fn other_inputs_or_an_unknown_run_keep_a_picture_that_differs_waiting() {
    // A styling change is a change of what the check reads: the picture waits for a look.
    let before = run_on("r0", "aaa", "inputs", &[still("card.png", Change::Changed)]);
    let given = verdict("card.png", &before.0.checks[0].keys["card.png"], "aaa");
    let styled = run_on("r1", "bbb", "styled", &[still("card.png", Change::Changed)]);
    let review = judged(
        "bbb",
        &[styled, before.clone()],
        &Actions::default(),
        std::slice::from_ref(&given),
        &[],
        None,
    );
    assert_eq!(review.state, State::Waits, "{review:?}");
    assert!(!review.pictures[0].unstable);

    // Without the run the verdict was given on, its inputs are not known.
    let now = run_on("r1", "bbb", "inputs", &[still("card.png", Change::Changed)]);
    let review = judged(
        "bbb",
        &[now],
        &Actions::default(),
        std::slice::from_ref(&given),
        &[],
        None,
    );
    assert_eq!(review.state, State::Waits, "{review:?}");

    // A check that names no inputs key proves nothing about them.
    let unkeyed = run(
        "r0",
        "aaa",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let now = run(
        "r1",
        "bbb",
        RunState::Done,
        &[still("card.png", Change::Changed)],
    );
    let given = verdict("card.png", &unkeyed.0.checks[0].keys["card.png"], "aaa");
    let review = judged(
        "bbb",
        &[now, unkeyed],
        &Actions::default(),
        &[given],
        &[],
        None,
    );
    assert_eq!(review.state, State::Waits, "{review:?}");
}

/// A film with the same pictures at other times: its held states up to `shift` seconds
/// later, and the stretch after its last anchor `tail` seconds longer (unknown to an older CLI).
fn late(name: &str, shift: f64, tail: Option<f64>) -> Item {
    let mut item = film(&[]);
    item.name = name.into();
    item.change = Change::Timing;
    let c = item.comparison.as_mut().unwrap();
    c.verdict = Likeness::Timing;
    c.max_shift = shift;
    c.tail = tail;
    item
}

#[test]
fn a_film_only_a_little_late_waits_for_nobody_and_a_much_later_one_waits() {
    let items = vec![
        late("jitter.webm", 0.3, Some(-0.2)),
        late("earlier.webm", -0.9, Some(0.0)),
        late("slower.webm", 1.4, Some(0.0)),
        late("longer.webm", 0.0, Some(1.5)),
        late("older.webm", 0.2, None),
        {
            // Every section a little late, which adds up to a much slower film.
            let mut adds_up = late("adds-up.webm", 0.9, Some(0.9));
            adds_up.comparison.as_mut().unwrap().total_after = 7.5;
            adds_up
        },
        {
            // All of what it is longer by is time its check called free, such as a load.
            let mut loads = late("loads.webm", 0.3, Some(0.0));
            let c = loads.comparison.as_mut().unwrap();
            (c.total_after, c.longer) = (7.5, Some(0.3));
            loads
        },
        {
            // As long as before, since a faster load made up for slower steps.
            let mut hidden = late("hidden.webm", 0.9, Some(0.9));
            hidden.comparison.as_mut().unwrap().longer = Some(1.4);
            hidden
        },
    ];
    let runs = [run("r1", "aaa", RunState::Done, &items)];
    let review = judged("aaa", &runs, &Actions::default(), &[], &[], None);
    let waiting: Vec<&str> = review.waiting().map(|p| p.name.as_str()).collect();
    assert_eq!(
        waiting,
        [
            "slower.webm",
            "longer.webm",
            "older.webm",
            "adds-up.webm",
            "hidden.webm"
        ],
        "past the second of budget in a state, its tail or outside free spans, or a comparison that did not say its tail"
    );
}

/// A review still waiting on CI while GitHub says every attempt of its head ended is stuck,
/// from when GitHub said so; while an attempt still goes it only runs.
#[test]
fn a_run_that_never_said_done_after_its_attempt_ended_is_stuck() {
    let runs = [run("r1", "aaa", RunState::Running, &[])];
    let going = judged("aaa", &runs, &attempts(&[], &[(7, 1)]), &[], &[], None);
    assert_eq!(going.state, State::Running);
    assert_eq!(going.stuck, None, "an attempt still goes");

    let ended = judged("aaa", &runs, &attempts(&[(7, 1)], &[]), &[], &[], None);
    assert_eq!(ended.state, State::Running);
    let stuck = ended.stuck.expect("stuck");
    assert_eq!(stuck.cause, StuckCause::Proving);
    assert_eq!(stuck.since, 1000.0);
    assert!(
        stuck.said.contains("still says CI is proving"),
        "{}",
        stuck.said
    );
    assert!(!stuck.shown(1000.0 + 60.0), "within the grace");
    assert!(stuck.shown(1000.0 + 600.0));
    assert!(
        !stuck.past_sweep(1000.0 + 600.0),
        "the sweep may not have looked yet"
    );
    assert!(stuck.past_sweep(1000.0 + 900.0));
}

/// A review that says cancelled though every job of the newest attempt passed is stuck: the
/// proof never reached the host. One whose job failed or was cancelled is not.
#[test]
fn cancelled_while_every_job_passed_is_stuck() {
    let runs = [run("r1", "aaa", RunState::Cancelled, &[])];
    let jobs = |conclusion: &str| {
        let mut actions = with_jobs(attempts(&[(7, 1)], &[]), &[(70, 7, 1, "proof")]);
        actions.jobs[0].conclusion = Some(conclusion.to_owned());
        actions
    };
    let passed = judged("aaa", &runs, &jobs("success"), &[], &[], None);
    assert_eq!(passed.state, State::Cancelled);
    assert_eq!(passed.stuck.map(|s| s.cause), Some(StuckCause::Cancelled));
    let cancelled = judged("aaa", &runs, &jobs("cancelled"), &[], &[], None);
    assert_eq!(cancelled.state, State::Cancelled);
    assert_eq!(
        cancelled.stuck, None,
        "a cancelled job is cancelled, not stuck"
    );
    let settled = judged("aaa", &[], &Actions::default(), &[], &[], None);
    assert_eq!(settled.stuck, None);
}

/// What a review asks of people, by kind, with GitHub saying it merges.
fn asked(review: &review::Review) -> Vec<AskKind> {
    let asks = review.asks(Merges::Cleanly, 2000.0);
    asks.into_iter().map(|a| a.kind).collect()
}

#[test]
fn a_head_asks_a_person_only_for_what_a_person_can_do() {
    let of = |runs: &[(Run, Option<Proof>)], notes: &[Note]| {
        judged("aaa", runs, &Actions::default(), &[], notes, None)
    };
    let done = |items: &[Item]| [run("r1", "aaa", RunState::Done, items)];
    let changed = [still("home", Change::Changed)];

    assert_eq!(asked(&of(&done(&changed), &[])), [AskKind::Look]);
    assert_eq!(asked(&of(&done(&[]), &[])), [AskKind::Merge]);
    // CI and the agent have the next step: nobody is asked.
    assert_eq!(asked(&of(&[], &[])), []);
    let running = [run("r1", "aaa", RunState::Running, &changed)];
    assert_eq!(asked(&of(&running, &[])), []);
    let open = [note("home", "wrong colour", NoteState::Open)];
    assert_eq!(asked(&of(&done(&changed), &open)), []);
}

#[test]
fn a_weaker_proof_asks_an_admin_unless_a_check_failed_too() {
    let of = |failing: bool| {
        let (r, proof) = run("r1", "aaa", RunState::Done, &[]);
        let mut proof = proof.unwrap();
        proof.weakened = vec![gone("tests")];
        if failing {
            proof.checks.push(entry("lint", Ran::Failed));
        }
        judged(
            "aaa",
            &[(r, Some(proof))],
            &Actions::default(),
            &[],
            &[],
            None,
        )
    };
    assert_eq!(asked(&of(false)), [AskKind::Accept]);
    assert_eq!(AskKind::Accept.needs(), Role::Admin);
    let broken = of(true);
    assert!(broken.weakenings_wait());
    assert_eq!(asked(&broken), [], "its head needs a push first");
}

#[test]
fn an_approved_head_asks_for_a_merge_only_once_github_says_it_merges() {
    let runs = [run("r1", "aaa", RunState::Done, &[])];
    let approved = judged("aaa", &runs, &Actions::default(), &[], &[], None);
    assert_eq!(approved.asks(Merges::Unknown, 0.0), []);
    let conflicts = approved.asks(Merges::Conflicts("main"), 0.0);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].kind, AskKind::Conflict);
    assert_eq!(conflicts[0].words, "Approved, but it conflicts with main.");

    let actions = Actions {
        conflict: Some("main".into()),
        ..Actions::default()
    };
    let unproven = judged("aaa", &[], &actions, &[], &[], None);
    assert_eq!(asked(&unproven), [AskKind::Conflict]);
}

#[test]
fn a_draft_keeps_its_review_and_asks_for_no_merge() {
    let draft = Actions {
        draft: true,
        ..Actions::default()
    };
    let runs = [run("r1", "aaa", RunState::Done, &[])];
    let ready = judged("aaa", &runs, &Actions::default(), &[], &[], None);
    let approved = judged("aaa", &runs, &draft, &[], &[], None);
    assert!(approved.draft);
    assert_eq!(approved.state, State::Approved, "its proof stands");
    assert_eq!(approved.title(), ready.title());
    assert_eq!(asked(&ready), [AskKind::Merge]);
    assert_eq!(asked(&approved), []);
    // Nor for one GitHub refused before it became a draft.
    let refused = Review {
        merging: Some(Merging::Refused { why: "no".into() }),
        ..approved.clone()
    };
    assert_eq!(asked(&refused), []);

    // What else it asks stays: its conflict here, its pictures below.
    let conflicts = approved.asks(Merges::Conflicts("main"), 0.0);
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].kind, AskKind::Conflict);
    let changed = [still("home", Change::Changed)];
    let runs = [run("r1", "aaa", RunState::Done, &changed)];
    let waits = judged("aaa", &runs, &draft, &[], &[], None);
    assert_eq!(asked(&waits), [AskKind::Look]);

    // Said only of a draft, so a review stored or read by an older version stays as it was.
    let said = |review: &Review| serde_json::to_value(review).unwrap().get("draft").cloned();
    assert_eq!(said(&approved), Some(serde_json::Value::Bool(true)));
    assert_eq!(said(&ready), None);
}

#[test]
fn a_merge_under_way_asks_nobody_and_one_github_refused_asks_again_with_why() {
    let runs = [run("r1", "aaa", RunState::Done, &[])];
    let approved = judged("aaa", &runs, &Actions::default(), &[], &[], None);
    let merging = |merging| Review {
        merging: Some(merging),
        ..approved.clone()
    };
    let words = |review: Review| -> Vec<String> {
        let asks = review.asks(Merges::Cleanly, 0.0);
        assert!(asks.iter().all(|a| a.kind == AskKind::Merge), "{asks:?}");
        asks.into_iter().map(|a| a.words).collect()
    };
    assert_eq!(
        words(merging(Merging::Ready {})),
        ["Proven, and nothing to look at."]
    );
    assert_eq!(words(merging(Merging::Asked {})), Vec::<String>::new());
    assert_eq!(words(merging(Merging::Merged {})), Vec::<String>::new());
    let why = "GitHub would not merge it: a check is missing.";
    let refused = Merging::Refused { why: why.into() };
    assert_eq!(words(merging(refused)), [why]);
    // One withdrawn asks again too, with why it was.
    let why = "The merge asked for at aaa was withdrawn: it is a draft.";
    let withdrawn = Review {
        merge_withdrawn: Some(why.into()),
        ..merging(Merging::Ready {})
    };
    assert_eq!(words(withdrawn), [why]);
}

#[test]
fn a_stuck_review_asks_a_person_only_after_the_sweep_looked_again() {
    let runs = [run("r1", "aaa", RunState::Running, &[])];
    let stuck = judged("aaa", &runs, &attempts(&[(1, 1)], &[]), &[], &[], None);
    let since = stuck.stuck.as_ref().expect("a stuck review").since;
    let late = since + review::STUCK_GRACE + review::SWEEP;
    assert_eq!(stuck.asks(Merges::Unknown, late - 1.0), []);
    let asks = stuck.asks(Merges::Unknown, late);
    assert_eq!(asks.len(), 1);
    assert_eq!(asks[0].kind, AskKind::Stuck);
}

/// A run of `checks` as a leg (or the gate, for none) of attempt `attempt` of a split proof, each
/// check (`id`, or `id@platform`) with an entry once it is done.
fn split(
    id: &str,
    leg: Option<&str>,
    attempt: u32,
    state: RunState,
    checks: &[&str],
) -> (Run, Option<Proof>) {
    let (mut run, mut proof) = run(id, "aaa", state, &[]);
    if let Source::Ci {
        leg: of,
        gate,
        run_attempt,
        ..
    } = &mut run.source
    {
        *of = leg.map(str::to_owned);
        *gate = leg.is_none();
        *run_attempt = attempt;
    }
    let entries: Vec<Check> = checks
        .iter()
        .map(|check| {
            let (name, platform) = check.split_once('@').unzip();
            Check {
                run: format!("{check} in {id}"),
                platform: platform.map(str::to_owned),
                ..entry(name.unwrap_or(check), Ran::Passed)
            }
        })
        .collect();
    run.checks.clear();
    for entry in &entries {
        // The host keeps a run's checks by id: the last one of a check on several platforms.
        run.checks.retain(|c| c.id != entry.id);
        run.checks.push(RunCheck {
            id: entry.id.clone(),
            started: Some(1.0),
            entry: (state == RunState::Done).then(|| entry.clone()),
            keys: BTreeMap::new(),
            since: BTreeMap::new(),
            look: None,
        });
    }
    if let Some(proof) = &mut proof {
        proof.checks = entries;
    }
    (run, proof)
}

/// What says what head `aaa` shows: each check that ended, with the run it is from.
fn evidence(runs: &[(Run, Option<Proof>)]) -> Vec<String> {
    let actions = Actions::default();
    let ci = review::evidence("aaa", runs, &actions);
    let mut said: Vec<String> = ci.checks.iter().map(|c| c.run.clone()).collect();
    said.sort();
    said
}

#[test]
fn what_a_head_shows_comes_from_each_legs_newest_run_that_did_not_stop() {
    let (done, going) = (RunState::Done, RunState::Running);
    let linux = split("linux", Some("linux"), 1, done, &["fmt"]);
    let macos = split("macos", Some("macos"), 1, done, &["ui"]);
    let first = vec![macos.clone(), linux.clone()];
    assert_eq!(evidence(&first), ["fmt in linux", "ui in macos"]);
    let with = |newer: (Run, Option<Proof>)| [vec![newer], first.clone()].concat();
    let again = split("again", Some("macos"), 2, going, &["ui"]);
    assert_eq!(evidence(&with(again)), ["fmt in linux"]);
    let cut = split("cut", Some("macos"), 2, RunState::Cancelled, &["ui"]);
    assert_eq!(evidence(&with(cut)), ["fmt in linux", "ui in macos"]);

    // Another head's runs, and a local run, which is the agent's word, show nothing of it.
    let (mut local, proof) = run("local", "aaa", done, &[]);
    local.source = Source::Local {
        login: "claude".into(),
    };
    let old = run("old", "bbb", done, &[]);
    assert_eq!(evidence(&[(local, proof), old]), Vec::<String>::new());
}

#[test]
fn a_gate_speaks_for_each_check_no_leg_took_up_again_after_it() {
    let (done, going) = (RunState::Done, RunState::Running);
    let linux = split("linux", Some("linux"), 1, done, &["fmt", "unit"]);
    // `base` was reused, so only the gate holds it.
    let gate = split("gate", None, 1, done, &["fmt", "unit", "base"]);
    let first = vec![gate, linux];
    let with = |newer: Vec<(Run, Option<Proof>)>| [newer, first.clone()].concat();
    // Its leg runs again with only one of its checks, as a plan that keeps the others has it.
    let again = split("again", Some("linux"), 2, going, &["fmt"]);
    let kept = ["base in gate", "unit in gate"];
    assert_eq!(evidence(&with(vec![again.clone()])), kept);
    // A gate that still runs, or that stopped, takes nothing away.
    for state in [going, RunState::Cancelled] {
        let next = split("gate 2", None, 2, state, &[]);
        assert_eq!(evidence(&with(vec![next, again.clone()])), kept);
    }
    let all = ["fmt", "unit", "base"];
    let next = split("gate 2", None, 2, done, &all);
    let ended = split("again", Some("linux"), 2, done, &["fmt"]);
    assert_eq!(
        evidence(&with(vec![next, ended])),
        [
            "base in gate 2",
            "fmt in again",
            "fmt in gate 2",
            "unit in gate 2"
        ]
    );
}

#[test]
fn a_gate_speaks_for_a_platform_whose_leg_did_not_take_the_check_up_again() {
    let (done, going) = (RunState::Done, RunState::Running);
    let linux = split(
        "linux",
        Some("linux"),
        1,
        done,
        &["unit@linux", "fmt@linux"],
    );
    let macos = split("macos", Some("macos"), 1, done, &["unit@macos"]);
    let all = ["unit@linux", "fmt@linux", "unit@macos"];
    let gate = split("gate", None, 1, done, &all);
    let first = vec![gate, macos, linux];
    // Linux runs only `fmt` again and macOS `unit`: what Linux showed of `unit` stands.
    let fmt = split("fmt", Some("linux"), 2, done, &["fmt@linux"]);
    let unit = |state| split("unit", Some("macos"), 2, state, &["unit@macos"]);
    let with = |newer: Vec<(Run, Option<Proof>)>| [newer, first.clone()].concat();
    assert_eq!(
        evidence(&with(vec![unit(going), fmt.clone()])),
        ["fmt@linux in fmt", "unit@linux in gate"],
        "an earlier run of the leg says which platform runs again"
    );
    assert_eq!(
        evidence(&with(vec![unit(done), fmt])),
        [
            "fmt@linux in fmt",
            "unit@linux in gate",
            "unit@macos in unit"
        ]
    );
    let pending = |newer: Vec<(Run, Option<Proof>)>| {
        let (runs, actions) = (with(newer), Actions::default());
        let pending = review::evidence("aaa", &runs, &actions).pending;
        pending.into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(pending(vec![unit(going)]), ["unit"], "macOS is not done");
    // A check's entry comes before red before green judged it, which only the run's end says.
    let mut judging = unit(done);
    judging.0.state = going;
    assert_eq!(pending(vec![judging]), ["unit"], "its run still judges it");
    for state in [done, RunState::Cancelled] {
        assert_eq!(
            pending(vec![unit(state)]),
            Vec::<String>::new(),
            "{state:?}"
        );
    }
    // A leg of the plan that waits for a machine may take any check, until the attempt ended.
    let mut waiting = unit(done);
    if let Source::Ci { planned, .. } = &mut waiting.0.source {
        *planned = vec!["linux".into(), "macos".into(), "windows".into()];
    }
    assert_eq!(
        pending(vec![waiting.clone()]),
        ["fmt", "unit"],
        "windows is to come"
    );
    let runs = with(vec![waiting]);
    let ended = attempts(&[(1, 2)], &[]);
    let left = review::evidence("aaa", &runs, &ended).pending;
    assert_eq!(left, Vec::<&str>::new(), "windows never came");
    // A leg never seen before may be any platform, so the gate's word for its check goes.
    let new = split("new", Some("arm"), 2, going, &["unit"]);
    let left = evidence(&with(vec![new]));
    assert!(
        !left
            .iter()
            .any(|c| c.ends_with("in gate") && c.starts_with("unit")),
        "{left:?}"
    );
}

#[test]
fn a_leg_that_stopped_keeps_every_check_open_while_ci_goes_on() {
    let (done, stopped) = (RunState::Done, RunState::Cancelled);
    let of = |id, leg, run: u64, state| {
        let mut leg = split(id, Some(leg), 1, state, &["unit"]);
        if let Source::Ci {
            run_id, planned, ..
        } = &mut leg.0.source
        {
            *run_id = run;
            *planned = vec!["linux".into(), "macos".into()];
        }
        leg
    };
    let pending = |runs: &[(Run, Option<Proof>)], actions: &Actions| {
        let pending = review::evidence("aaa", runs, actions).pending;
        pending.into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    let none = Vec::<String>::new();
    let linux = of("linux", "linux", 1, done);
    let macos = of("macos", "macos", 1, stopped);
    // Another workflow run of the head took over and still plans, or waits for a machine.
    let next = attempts(&[(1, 1)], &[(2, 1)]);
    let ended = attempts(&[(1, 1), (2, 1)], &[]);
    for (runs, what) in [
        (vec![macos.clone(), linux.clone()], "macOS stopped"),
        (vec![linux.clone()], "macOS never opened"),
        (
            vec![
                of("linux 2", "linux", 2, done),
                macos.clone(),
                linux.clone(),
            ],
            "only Linux proved again",
        ),
    ] {
        assert_eq!(pending(&runs, &next), ["unit"], "{what}");
        assert_eq!(
            pending(&runs, &ended),
            none,
            "{what}, and nothing is to come"
        );
    }
    // A pass both legs gave stands until a leg opens again, and a gate that stopped takes no
    // check with it.
    let both = vec![
        split("gate", None, 1, stopped, &[]),
        of("macos", "macos", 1, done),
        linux,
    ];
    assert_eq!(pending(&both, &next), none, "both legs proved it");
}

#[test]
fn a_leg_that_ended_without_its_proof_leaves_its_checks_unproven() {
    let (done, stopped) = (RunState::Done, RunState::Cancelled);
    let of = |id, leg, attempt, state, checks: &[&str]| {
        let mut run = split(id, leg, attempt, state, checks);
        if let Source::Ci { planned, .. } = &mut run.0.source {
            *planned = vec!["linux".into(), "macos".into()];
        }
        run
    };
    let lost = |runs: &[(Run, Option<Proof>)], actions: &Actions| {
        let lost = review::evidence("aaa", runs, actions).lost;
        lost.into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    let none = Vec::<String>::new();
    let first = attempts(&[(1, 1)], &[]);
    let second = attempts(&[(1, 1), (1, 2)], &[]);
    let linux = of("linux", Some("linux"), 1, done, &["fmt", "unit"]);
    let macos = |id, attempt, state| of(id, Some("macos"), attempt, state, &["unit", "ui"]);
    let cut = macos("macos", 1, stopped);
    let gate = |attempt, state| of("gate", None, attempt, state, &["fmt", "unit", "ui"]);

    // Its run named them, whether or not the gate stopped with it.
    let runs = vec![cut.clone(), linux.clone()];
    assert_eq!(lost(&runs, &first), ["ui", "unit"]);
    let runs = vec![gate(1, stopped), cut.clone(), linux.clone()];
    assert_eq!(lost(&runs, &first), ["ui", "unit"]);
    // One that opened no run may have been to prove any of them.
    let unopened = [linux.clone()];
    assert_eq!(lost(&unopened, &first), ["fmt", "unit"]);

    // A gate that finished after it says what came of them, one before it does not.
    let runs = vec![gate(1, done), cut.clone(), linux.clone()];
    assert_eq!(lost(&runs, &first), none);
    let runs = vec![gate(1, done), linux.clone()];
    assert_eq!(lost(&runs, &first), none);
    // A leg proved before, or again, lost nothing.
    let runs = vec![macos("again", 2, done), cut.clone(), linux.clone()];
    assert_eq!(lost(&runs, &second), none);
    let runs = vec![
        macos("again", 2, stopped),
        macos("macos", 1, done),
        linux.clone(),
    ];
    assert_eq!(lost(&runs, &second), none);
    // While CI goes on nothing is lost yet.
    let on = attempts(&[(1, 1)], &[(1, 2)]);
    assert_eq!(lost(&[cut, linux], &on), none);
}
