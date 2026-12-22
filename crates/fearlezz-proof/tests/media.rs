//! Grouping changed stills by the change they show, and reading what a comparison says of it.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

use fearlezz_proof::media::{Comparison, Key, Part, Verdict, same_change};

fn key(hex: &str) -> Key {
    hex.parse().unwrap()
}

/// A changed still of 1280 by 800 whose whole change is `change`, with one part keyed `c0000c`.
fn still(change: Option<&str>) -> Comparison {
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
        tint: Some(key("fffeef")),
        parts: vec![Part {
            area: [0, 0, 50, 20],
            key: key("c0000c"),
        }],
        change: change.map(str::to_owned),
    }
}

fn grouped(all: &[Comparison]) -> Vec<Vec<usize>> {
    same_change(&all.iter().map(Some).collect::<Vec<_>>())
}

/// Stills are one group by their whole change alone: the tint and the keys, the same for all of
/// these, are only the most common colours, which other words in the same colours share.
#[test]
fn stills_with_exactly_the_same_change_are_one_group() {
    let all = [
        still(Some("aa")),
        still(Some("bb")),
        still(Some("aa")),
        still(Some("cc")),
        still(Some("bb")),
    ];
    assert_eq!(grouped(&all), [vec![0, 2], vec![1, 4]]);
}

/// A comparison that does not say its whole change (a film, a still of another size, one from
/// an older CLI, or none at all) never joins a group.
#[test]
fn a_still_that_does_not_say_its_change_never_joins() {
    let mut film = still(Some("aa"));
    film.still = false;
    let mut same = still(Some("aa"));
    same.verdict = Verdict::Same;
    let older = still(None);
    let all = [film.clone(), film, same.clone(), same, older.clone(), older];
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
    assert!(c.tint.is_none() && c.parts.is_empty() && c.change.is_none());
    let text = serde_json::to_string(&c).unwrap();
    for field in ["tint", "parts", "\"change\""] {
        assert!(!text.contains(field), "{text}");
    }
    let keyed = serde_json::to_value(still(Some("aa"))).unwrap();
    assert_eq!(keyed["tint"], "fffeef");
    assert_eq!(keyed["change"], "aa");
    assert_eq!(
        keyed["parts"],
        serde_json::json!([{"box": [0, 0, 50, 20], "key": "c0000c"}])
    );
}
