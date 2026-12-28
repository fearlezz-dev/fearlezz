//! Which film that varies by itself waits for no person. The host reads a proof it did not make,
//! so the rule holds on what the proof shows, not on its word.

use fearlezz_proof::Proof;
use fearlezz_proof::asked::{Link, Part, Seen, Standing};
use fearlezz_proof::events::Run;
use fearlezz_proof::look::Look;
use serde_json::{Value, json};

/// The cases the page answers too (`varies.json`, whose README says how it reads).
fn cases() -> Value {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fearlezz/tests/fixtures/compare/varies.json"
    );
    serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap()
}

/// `with` merged into `into`; null takes a field away.
fn merge(into: &mut Value, with: &Value) {
    let (Some(fields), Some(with)) = (into.as_object_mut(), with.as_object()) else {
        *into = with.clone();
        return;
    };
    for (name, value) in with {
        if value.is_null() {
            fields.remove(name);
        } else {
            merge(fields.entry(name).or_insert(Value::Null), value);
        }
    }
}

#[test]
fn a_changed_film_waits_for_nobody_only_when_the_base_explains_all_of_it() {
    let cases = cases();
    let all = cases["cases"].as_array().unwrap();
    assert!(all.len() > 20);
    let mut wrong = Vec::new();
    for case in all {
        let mut film = cases["film"].clone();
        merge(&mut film, &case["with"]);
        let look =
            json!({"check": "screens", "base_commit": "b", "base_result": "r", "items": [film]});
        let asks = serde_json::from_value::<Look>(look).map(|l| l.to_look_at() == 1);
        if !matches!(asks, Ok(asks) if asks == (case["asks"] == true)) {
            wrong.push(format!("{}: {asks:?}", case["what"]));
        }
    }
    assert_eq!(wrong, [""; 0]);
}

/// A reader that did not make the proof believes it only of files it knows itself.
#[test]
fn evidence_counts_only_for_the_very_files_a_reader_knows() {
    let film = &cases()["film"];
    let print = |which: &str| film["varies"]["films"][which].as_str().map(str::to_owned);
    let asks = |before: Option<String>, after: Option<String>, saved: Option<String>| {
        let mut look = proof(film).looks.remove(0);
        look.keep_evidence(
            |path| match path {
                p if film["before"] == p => before.clone(),
                p if film["after"] == p => after.clone(),
                _ => None,
            },
            |name, varies| name == "home.webm" && Some(&varies.films.saved) == saved.as_ref(),
        );
        assert_eq!(look.items[0].varies.is_none(), look.to_look_at() == 1);
        look.to_look_at() == 1
    };
    let (before, after, saved) = (print("before"), print("after"), print("saved"));
    let other = Some("0".repeat(64));
    let all = |b: &Option<String>, a: &Option<String>, s: &Option<String>| {
        asks(b.clone(), a.clone(), s.clone())
    };
    assert!(!all(&before, &after, &saved), "the very files");
    assert!(all(&other, &after, &saved), "another before");
    assert!(all(&before, &other, &saved), "another after");
    assert!(all(&before, &after, &other), "another saved film");
    assert!(all(&None, &after, &saved), "a before nobody holds");
    assert!(all(&before, &None, &saved), "an after nobody holds");
    assert!(all(&before, &after, &None), "a saved film nobody knows");
    assert!(all(&after, &before, &saved), "the two sides swapped");
}

/// A proof of a feature that touches no test, whose check took `film`.
fn proof(film: &Value) -> Proof {
    serde_json::from_value(json!({
        "schema": 1, "commit": "c", "head": "h", "base": "main", "weakened": [],
        "claim": "feature", "untested": ["src/lib.rs"],
        "checks": [{
            "id": "screens", "run": "shoot", "stage": "look", "outcome": "passed", "seconds": 1.0,
        }],
        "looks": [{"check": "screens", "base_commit": "b", "base_result": "r", "items": [film]}],
    }))
    .unwrap()
}

fn said(proof: &Proof) -> Vec<String> {
    proof.unshown().iter().map(|u| u.item().what).collect()
}

const CLAIM: &str = "no test shows the new behavior";

#[test]
fn a_film_that_varies_by_itself_shows_no_claim_and_counts_apart() {
    let film = &cases()["film"];
    let of_it = proof(film);
    assert_eq!(said(&of_it), [CLAIM]);
    let look: &Look = &of_it.looks[0];
    assert_eq!(
        (look.counts().as_str(), look.to_look_at()),
        ("1 varying", 0)
    );
    // Without the evidence a person sees the change there.
    let mut asks = film.clone();
    merge(&mut asks, &json!({"varies": null}));
    let of_it = proof(&asks);
    assert_eq!(said(&of_it), [""; 0]);
    assert_eq!(of_it.looks[0].counts(), "1 changed");
}

/// Nobody is asked about it, but that nothing is on it is still said.
#[test]
fn a_film_that_varies_and_went_blank_is_still_said_to_be_blank() {
    let mut film = cases()["film"].clone();
    merge(&mut film, &json!({"blank": true}));
    assert_eq!(
        said(&proof(&film)),
        [CLAIM, "1 picture of `screens` is blank"]
    );
}

/// That nobody is asked is no yes: a part of the work it was to show stays weak.
#[test]
fn a_film_that_varies_by_itself_shows_no_part_of_the_work() {
    let proof = proof(&cases()["film"]);
    let (checks, looks) = (Vec::from_iter(&proof.checks), Vec::from_iter(&proof.looks));
    let seen = Seen {
        checks: &checks,
        looks: &looks,
        pictures: &[],
        pending: &[],
        lost: &[],
        going: false,
    };
    let part = Part {
        links: Link::parse("screens: home.webm").into_iter().collect(),
        ..Part::new("a part")
    };
    assert_eq!(seen.part(&part).unwrap().standing, Standing::Weak);
}

/// A run of head `head` whose check took `film`, on the leg `leg`.
fn leg(leg: &str, head: &str, state: &str, film: &Value) -> Run {
    serde_json::from_value(json!({
        "id": leg, "head": head, "base": "main", "state": state, "opened": 1.0,
        "source": {
            "kind": "ci", "job": "leg", "run_id": 1, "run_attempt": 1, "runner_name": "r",
            "leg": leg, "planned": [leg],
        },
        "checks": [{"id": "screens", "look": {
            "check": "screens", "base_commit": "b", "base_result": "r", "items": [film],
        }}],
    }))
    .unwrap()
}

/// A gate says that no picture may show the claim before the host judged the evidence its legs
/// found. A film whose evidence the host left out asks a person, who may see the change there.
#[test]
fn a_gate_warns_of_a_claim_no_picture_shows_only_while_the_evidence_holds() {
    let varies = cases()["film"].clone();
    let mut asks = varies.clone();
    merge(&mut asks, &json!({"varies": null}));
    let mut same = asks.clone();
    merge(&mut same, &json!({"change": "same"}));
    let mut flaky = asks.clone();
    merge(&mut flaky, &json!({"flaky": true}));
    let mut gate = proof(&varies);
    gate.leave_looks();
    assert_eq!(gate.seen, Some(false));
    let hears = |older: &[Run]| {
        let mut gate = gate.clone();
        gate.hear_legs("h", older);
        said(&gate)
    };
    let done = |name: &str, film: &Value| leg(name, "h", "done", film);

    assert_eq!(hears(&[done("linux", &asks)]), [""; 0], "a person is asked");
    assert_eq!(
        hears(&[done("mac", &same), done("linux", &asks)]),
        [""; 0],
        "of any leg"
    );
    for (what, older) in [
        ("no leg", vec![]),
        ("the evidence holds", vec![done("linux", &varies)]),
        ("nothing changed", vec![done("linux", &same)]),
        ("a flaky film", vec![done("linux", &flaky)]),
        ("another head", vec![leg("linux", "g", "done", &asks)]),
        (
            "a run that was cancelled",
            vec![leg("linux", "h", "cancelled", &asks)],
        ),
        (
            "a run a newer one of its leg replaced",
            vec![done("linux", &same), done("linux", &asks)],
        ),
    ] {
        assert_eq!(hears(&older), [CLAIM], "{what}");
    }

    // A gate that saw a picture, or is too old to say, is not judged by its legs.
    for seen in [Some(true), None] {
        let mut gate = gate.clone();
        gate.seen = seen;
        gate.hear_legs("h", &[done("linux", &asks)]);
        assert_eq!(gate.seen, seen);
    }
}
