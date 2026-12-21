//! Grouping changed stills by the change they show, and reading what a comparison says of it.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

use fearlezz_proof::media::{Comparison, Key, Part, Verdict, same_change};

fn key(hex: &str) -> Key {
    hex.parse().unwrap()
}

/// A changed still of 1280 by 800 whose change has these `parts` keys and this `tint`.
fn still(tint: Option<&str>, parts: &[&str]) -> Comparison {
    Comparison {
        verdict: Verdict::Changed,
        still: true,
        size_before: (1280, 800),
        size_after: (1280, 800),
        total_before: 0.04,
        total_after: 0.04,
        max_shift: 0.0,
        max_shift_at: None,
        tail: None,
        states_before: 1,
        states_after: 1,
        moments: Vec::new(),
        pairs: Vec::new(),
        marks_changed: false,
        timeline: Vec::new(),
        tint: tint.map(key),
        parts: parts
            .iter()
            .enumerate()
            .map(|(i, k)| Part {
                area: [0, 100 * i as u32, 50, 100 * i as u32 + 20],
                key: key(k),
            })
            .collect(),
    }
}

fn grouped(all: &[Comparison]) -> Vec<Vec<usize>> {
    same_change(&all.iter().map(Some).collect::<Vec<_>>())
}

#[test]
fn stills_with_exactly_the_same_keys_are_one_group() {
    let all = [
        still(None, &["c0000c"]),
        still(None, &["0000a0"]),
        still(None, &["c0000c"]),
        still(None, &["0000a0", "0000a0"]),
    ];
    assert_eq!(grouped(&all), [vec![0, 2], vec![1, 3]]);
}

/// A still with one more change than the others shows something they do not: it stays apart,
/// since a wrong merge would hide that change, where a missed one only costs time.
#[test]
fn a_still_with_an_extra_change_stays_apart() {
    let all = [
        still(None, &["c0000c"]),
        still(None, &["c0000c", "0000a0"]),
        still(None, &["c0000c"]),
    ];
    assert_eq!(grouped(&all), [vec![0, 2]]);
}

#[test]
fn the_tint_is_part_of_the_keys() {
    let all = [
        still(Some("fffeef"), &["c0000c"]),
        still(None, &["c0000c"]),
        still(Some("fffeef"), &["c0000c"]),
        still(Some("000111"), &["c0000c"]),
        still(Some("fffeef"), &[]),
        still(None, &["fffeef"]),
    ];
    assert_eq!(grouped(&all), [vec![0, 2]]);
}

/// A comparison that says nothing of its change (a film, a still of another size, one from a
/// CLI that did not key it, or none at all) never joins a group.
#[test]
fn a_still_without_keys_never_joins() {
    let mut film = still(None, &["c0000c"]);
    film.still = false;
    let mut same = still(None, &["c0000c"]);
    same.verdict = Verdict::Same;
    let bare = still(None, &[]);
    let all = [film.clone(), film, same.clone(), same, bare.clone(), bare];
    assert_eq!(grouped(&all), Vec::<Vec<usize>>::new());
    assert_eq!(same_change(&[None, None]), Vec::<Vec<usize>>::new());
}

#[test]
fn a_key_is_six_hex_digits_one_per_channel_level() {
    let k = key("c0000c");
    assert_eq!(k.0, [12, 0, 0, 0, 0, 12]);
    assert_eq!(k.to_string(), "c0000c");
    for bad in ["c0000", "c0000c0", "g0000c", "C0000C"] {
        assert!(bad.parse::<Key>().is_err(), "{bad}");
    }
    assert_eq!(serde_json::to_string(&k).unwrap(), "\"c0000c\"");
    serde_json::from_str::<Key>("\"xyz\"").unwrap_err();
}

/// A bundle written before stills were keyed still reads, with no tint and no parts, and a
/// comparison without them writes neither.
#[test]
fn a_comparison_without_keys_reads_and_writes_without_them() {
    let old = r#"{"verdict":"changed","still":true,"size_before":[10,10],"size_after":[10,10],
        "total_before":0.04,"total_after":0.04,"max_shift":0.0,"max_shift_at":null,
        "states_before":1,"states_after":1,"moments":[],"pairs":[]}"#;
    let c: Comparison = serde_json::from_str(old).unwrap();
    assert!(c.tint.is_none() && c.parts.is_empty());
    let text = serde_json::to_string(&c).unwrap();
    assert!(!text.contains("tint") && !text.contains("parts"), "{text}");
    let keyed = serde_json::to_value(still(Some("fffeef"), &["c0000c"])).unwrap();
    assert_eq!(keyed["tint"], "fffeef");
    assert_eq!(
        keyed["parts"],
        serde_json::json!([{"box": [0, 0, 50, 20], "key": "c0000c"}])
    );
}
