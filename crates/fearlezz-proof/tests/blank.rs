//! What a proof says of pictures with nothing on them, and that they show no claim. The proofs
//! are read from JSON, as an older bundle or another tool writes them.

use fearlezz_proof::Proof;
use serde_json::{Value, json};

/// A new picture, blank when `blank` says so.
fn new(name: &str, blank: bool) -> Value {
    let mut item = json!({
        "name": name, "kind": "still", "change": "new", "summary": "new",
        "after": format!("looks/s/{name}"),
    });
    if blank {
        item["blank"] = json!(true);
    }
    item
}

/// A proof whose check `screens` took `items`, of a feature that touches no test when
/// `untested`.
fn proof(items: &[Value], untested: bool) -> Value {
    let mut proof = json!({
        "schema": 1, "commit": "c", "head": "h", "base": "main", "weakened": [],
        "checks": [{
            "id": "screens", "run": "shoot", "stage": "look", "outcome": "passed", "seconds": 1.0,
        }],
        "looks": [{"check": "screens", "base_commit": "b", "base_result": "r", "items": items}],
    });
    if untested {
        proof["claim"] = json!("feature");
        proof["untested"] = json!(["src/lib.rs"]);
    }
    proof
}

/// What each thing the proof does not show is called.
fn said(proof: Value) -> Vec<String> {
    let proof: Proof = serde_json::from_value(proof).unwrap();
    assert!(proof.blockers().is_empty(), "a warning never blocks");
    proof.unshown().iter().map(|u| u.item().what).collect()
}

const BLANK: &str = "1 picture of `screens` is blank";
const CLAIM: &str = "no test shows the new behavior";

#[test]
fn a_blank_picture_shows_no_claim() {
    assert_eq!(said(proof(&[new("a", true)], true)), [CLAIM, BLANK]);
    // One with something on it may show it, whatever is beside it.
    let both = [new("a", true), new("b", false)];
    assert_eq!(said(proof(&both, true)), [BLANK]);
}

/// What left a screen can be the change itself, so a person judges it.
#[test]
fn a_picture_that_went_blank_may_still_show_the_claim() {
    let mut went = new("a", true);
    went["change"] = json!("changed");
    went["before"] = json!("looks/s/before");
    assert_eq!(said(proof(&[went], true)), [BLANK]);
}

#[test]
fn a_leg_leaves_it_to_the_gate() {
    let mut leg = proof(&[new("a", true)], false);
    assert_eq!(said(leg.clone()), [BLANK]);
    leg["leg"] = json!("linux");
    assert!(said(leg).is_empty());
}

#[test]
fn a_flaky_picture_and_an_older_proof_say_nothing() {
    let mut flaky = new("a", true);
    flaky["flaky"] = json!(true);
    assert!(said(proof(&[flaky], false)).is_empty());
    assert!(said(proof(&[new("a", false)], false)).is_empty());
}

#[test]
fn only_a_blank_picture_says_so_in_the_bundle() {
    let kept: Proof =
        serde_json::from_value(proof(&[new("a", true), new("b", false)], false)).unwrap();
    let written = serde_json::to_value(&kept).unwrap();
    let items = &written["looks"][0]["items"];
    assert_eq!(items[0]["blank"], json!(true), "{written:#}");
    assert!(items[1].get("blank").is_none(), "{written:#}");
}
