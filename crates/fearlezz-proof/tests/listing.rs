//! A repository page's listing: where each work stands and what waits on it, worded by the
//! host so the page only shows it. A work whose head has a review stands where the review says,
//! as its own page does; only a local run, or a work with no review yet, is worded from its
//! newest run.

use fearlezz_proof::Pull;
use fearlezz_proof::events::{Latest, Listed, RunState, Share, Source, Standing, Work};
use fearlezz_proof::floor::{Part, Weakening};
use fearlezz_proof::review::{Review, State, Title};

fn listed(
    latest: Option<RunState>,
    failed: u32,
    pictures: u32,
    notes: u32,
    weakened: bool,
) -> Listed {
    Listed {
        work: Work {
            repository: "owner/repo".into(),
            branch: "a".into(),
            pull: None,
            closed: false,
        },
        path: "/owner/repo/work/a".into(),
        seq: 1,
        active: 1.0,
        latest: latest.map(|state| Latest {
            head: "h".into(),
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
                turn: None,
            },
            state,
            failed,
        }),
        pictures,
        notes,
        weakened,
        conflict: None,
        ci_failed: false,
        standing: Standing::None,
        word: String::new(),
        waits: Vec::new(),
    }
    .worded(None)
}

/// The review of the head `h` standing at `state`, with nothing in it.
fn review(state: State) -> Review {
    Review {
        head: "h".into(),
        state,
        pictures: Vec::new(),
        weakened: Vec::new(),
        to_accept: None,
        accept: None,
        broken: false,
        notes: Vec::new(),
        preview: None,
        missing: Vec::new(),
        conflict: None,
        draft: false,
        title: Title::default(),
        stuck: None,
        merging: None,
        merge_withdrawn: None,
    }
}

#[test]
fn a_work_with_a_review_stands_where_its_review_says() {
    let worded = |latest: Option<RunState>, state: State| {
        let row = listed(latest, 0, 0, 0, false).worded(Some(&review(state)));
        (row.standing, row.word)
    };
    let done = Some(RunState::Done);
    // The newest run passed, but CI has not opened a run of the head pushed since.
    assert_eq!(
        worded(done, State::Ci),
        (Standing::Running, "waits for CI".into())
    );
    // One leg passed while another still runs.
    assert_eq!(
        worded(done, State::Running),
        (Standing::Running, "running".into())
    );
    assert_eq!(
        worded(done, State::Failed),
        (Standing::Failed, "failed".into())
    );
    assert_eq!(
        worded(done, State::Cancelled),
        (Standing::Cancelled, "stopped".into())
    );
    assert_eq!(
        worded(done, State::NeedsChange),
        (Standing::Failed, "needs change".into())
    );
    assert_eq!(
        worded(done, State::Waits),
        (Standing::Waits, "waits for a person".into())
    );
    assert_eq!(
        worded(done, State::Approved),
        (Standing::Passed, "passed".into())
    );
    // A work with no run yet has nothing to stand on, whatever its review waits for.
    assert_eq!(
        worded(None, State::Ci),
        (Standing::None, "no run yet".into())
    );
}

#[test]
fn a_work_that_conflicts_with_its_base_keeps_where_its_proof_stands() {
    let conflicting = |latest: Option<RunState>, state: State| {
        let row = Listed {
            conflict: Some("main".into()),
            ..listed(latest, 0, 0, 0, false)
        }
        .worded(Some(&review(state)));
        (row.standing, row.word, row.conflict)
    };
    let base = Some("main".to_owned());
    let done = Some(RunState::Done);
    // Approved, then its base moved on: it still passed, and the row holds the conflict too.
    assert_eq!(
        conflicting(done, State::Approved),
        (Standing::Passed, "passed".into(), base.clone())
    );
    assert_eq!(
        conflicting(done, State::Waits),
        (Standing::Waits, "waits for a person".into(), base)
    );
}

#[test]
fn a_newest_run_that_failed_or_stopped_says_so_first_as_the_work_page_does() {
    // One leg failed while another still runs, or a new head waits for CI: the failure shows.
    for state in [State::Running, State::Ci, State::Failed] {
        let row = listed(Some(RunState::Done), 1, 0, 0, true).worded(Some(&review(state)));
        assert_eq!(row.standing, Standing::Failed, "{state:?}");
    }
    let row = listed(Some(RunState::Cancelled), 0, 0, 0, false).worded(Some(&review(State::Ci)));
    assert_eq!(row.standing, Standing::Cancelled);
    let row =
        listed(Some(RunState::Running), 0, 0, 0, false).worded(Some(&review(State::Approved)));
    assert_eq!(row.standing, Standing::Running);
}

#[test]
fn a_weakening_that_waits_for_an_accept_waits_for_a_person_not_fails() {
    let mut waiting = review(State::Failed);
    waiting.weakened = vec![weakening()];
    let row = listed(Some(RunState::Done), 0, 0, 0, true).worded(Some(&waiting));
    assert_eq!(row.standing, Standing::Waits);
}

#[test]
fn a_local_run_is_worded_from_itself_whatever_the_review_says() {
    let mut local = listed(Some(RunState::Running), 0, 0, 0, false);
    if let Some(latest) = &mut local.latest {
        latest.source = Source::Local {
            login: "dev".into(),
        };
    }
    let row = local.worded(Some(&review(State::Approved)));
    assert_eq!(row.standing, Standing::Running);
}

/// The check `tests` taken out.
fn weakening() -> Weakening {
    Weakening {
        part: Part::Check("tests".into()),
        hows: vec!["it is gone".into()],
        was: Some("[check.tests]".into()),
        now: None,
    }
}

/// The pull request of the head `h` whose newest run is a local one of the state `ended`.
fn run_locally(ended: RunState) -> Listed {
    let mut row = listed(Some(ended), 0, 0, 0, false);
    row.work.pull = Some(Pull {
        number: 7,
        title: "a".into(),
        url: None,
    });
    if let Some(latest) = &mut row.latest {
        latest.source = Source::Local {
            login: "dev".into(),
        };
    }
    row
}

#[test]
fn a_local_run_hides_that_ci_failed_the_newest_head_of_an_open_pull_request() {
    let mut failed = review(State::Failed);
    failed.broken = true;
    let hides = |row: &Listed, review: &Review| row.hides_failed_ci(Some("h"), Some(review));
    for ended in [RunState::Done, RunState::Running, RunState::Cancelled] {
        assert!(hides(&run_locally(ended), &failed), "{ended:?}");
    }
    // A weakening that waits beside the failed check changes nothing of it.
    let mut both = failed.clone();
    both.weakened = vec![weakening()];
    assert!(hides(&run_locally(RunState::Done), &both));

    // The weakening alone waits for an admin, and a review stored before the host kept why its
    // proof failed does not say.
    let mut weaker = both.clone();
    weaker.broken = false;
    assert!(!hides(&run_locally(RunState::Done), &weaker));
    assert!(!hides(&run_locally(RunState::Done), &review(State::Failed)));
    // CI proves the head again, or ended otherwise since.
    for state in [
        State::Ci,
        State::Conflict,
        State::Running,
        State::Cancelled,
        State::NeedsChange,
        State::Waits,
        State::Approved,
    ] {
        let mut now = failed.clone();
        now.state = state;
        assert!(!hides(&run_locally(RunState::Done), &now), "{state:?}");
    }
    // The review is of an older head, or none is known.
    let row = run_locally(RunState::Done);
    assert!(!row.hides_failed_ci(Some("pushed since"), Some(&failed)));
    assert!(!row.hides_failed_ci(None, Some(&failed)));
    assert!(!row.hides_failed_ci(Some("h"), None));
    // Its newest run is CI's, which says so itself; it is closed; it has no pull request.
    let mut ci = row.clone();
    ci.latest = listed(Some(RunState::Done), 1, 0, 0, false).latest;
    let mut closed = row.clone();
    closed.work.closed = true;
    let mut branch = row.clone();
    branch.work.pull = None;
    for other in [ci, closed, branch] {
        assert!(!hides(&other, &failed), "{other:?}");
    }
}

#[test]
fn that_ci_failed_is_left_out_unless_it_did() {
    let mut row = run_locally(RunState::Done);
    let sent = serde_json::to_value(&row).unwrap();
    assert!(sent.get("ci_failed").is_none(), "{sent}");
    // An older host does not send it.
    let read: Listed = serde_json::from_value(sent).unwrap();
    assert!(!read.ci_failed);
    row.ci_failed = true;
    assert_eq!(serde_json::to_value(&row).unwrap()["ci_failed"], true);
}

#[test]
fn each_work_says_where_its_newest_run_stands() {
    let standing = |l: Listed| (l.standing, l.word);
    let done = Some(RunState::Done);
    assert_eq!(
        standing(listed(None, 0, 0, 0, false)),
        (Standing::None, "no run yet".into())
    );
    assert_eq!(
        standing(listed(Some(RunState::Running), 0, 0, 0, false)),
        (Standing::Running, "running".into())
    );
    assert_eq!(
        standing(listed(done, 2, 0, 0, false)),
        (Standing::Failed, "failed".into())
    );
    assert_eq!(
        standing(listed(done, 0, 0, 0, false)),
        (Standing::Passed, "passed".into())
    );
    assert_eq!(
        standing(listed(Some(RunState::Cancelled), 0, 0, 0, false)),
        (Standing::Cancelled, "stopped".into())
    );
    // Passed checks with pictures, notes or a weakening still open wait for a person.
    assert_eq!(
        standing(listed(done, 0, 0, 0, true)),
        (Standing::Waits, "waits for a person".into())
    );
    assert_eq!(standing(listed(done, 0, 2, 0, false)).0, Standing::Waits);
}

#[test]
fn a_head_no_ci_ran_for_as_it_conflicts_says_so_whatever_its_newest_run_said() {
    let conflicting = |latest: Option<RunState>| {
        Listed {
            conflict: Some("main".into()),
            ..listed(latest, 0, 0, 1, false)
        }
        .worded(Some(&review(State::Conflict)))
    };
    for latest in [None, Some(RunState::Done), Some(RunState::Running)] {
        let row = conflicting(latest);
        assert_eq!(row.standing, Standing::Conflict);
        assert_eq!(row.word, "merge conflict with main");
        assert_eq!(row.waits, ["1 open note"]);
    }
}

#[test]
fn each_work_says_what_waits_on_it() {
    assert_eq!(
        listed(None, 0, 1, 2, true).waits,
        [
            "1 picture to look at",
            "2 open notes",
            "a weakening to accept"
        ]
    );
    assert_eq!(
        listed(None, 0, 3, 1, false).waits,
        ["3 pictures to look at", "1 open note"]
    );
    assert_eq!(listed(None, 0, 0, 0, false).waits, Vec::<String>::new());
}

#[test]
fn a_share_reads_as_the_host_lists_it() {
    let share: Share = serde_json::from_value(
        serde_json::json!({"id": "s1", "made_by": "writer", "made_at": 5.0}),
    )
    .unwrap();
    assert_eq!(share.made_by, "writer");
}
