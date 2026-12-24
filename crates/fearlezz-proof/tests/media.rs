//! Grouping changed stills by the change they show, and reading what a comparison says of it.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

use fearlezz_proof::media::{Comparison, Key, Part, Spot, Verdict, same_change};

fn key(hex: &str) -> Key {
    hex.parse().unwrap()
}

/// A changed still of 1280 by 800 on which each of `changes` changed, side by side, with one part keyed
/// `c0000c`.
fn still(changes: &[&str]) -> Comparison {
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
        longer: None,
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
        spots: changes
            .iter()
            .zip(0..)
            .map(|(c, i)| Spot {
                change: (*c).to_owned(),
                boxes: vec![[i * 100, 0, i * 100 + 50, 20]],
            })
            .collect(),
    }
}

fn grouped(all: &[Comparison]) -> Vec<Vec<usize>> {
    same_change(&all.iter().map(Some).collect::<Vec<_>>())
}

/// Stills are one group by their spots alone: the tint and the keys, the same for all of these,
/// are only the most common colours, which other words in the same colours share.
#[test]
fn stills_with_exactly_the_same_change_are_one_group() {
    let all = ["aa", "bb", "aa", "cc", "bb"].map(|c| still(&[c]));
    assert_eq!(grouped(&all), [vec![0, 2], vec![1, 4]]);
}

/// The still on which most changed is looked at, and answers for those on which only some of it
/// did; what changed on no still looked at before is looked at on its own.
#[test]
fn a_still_answers_for_those_on_which_only_some_of_it_changed() {
    let all = [
        still(&["aa"]),
        still(&["bb"]),
        still(&["aa", "bb"]),
        still(&["aa", "cc"]),
        still(&["dd", "aa"]),
    ];
    assert_eq!(grouped(&all), [vec![2, 0, 1]]);
}

/// Two stills that together show all that changed on a third do not answer for it: who said yes
/// to one of them has not seen the rest.
#[test]
fn stills_answer_for_no_other_together() {
    let all = [
        still(&["aa", "bb"]),
        still(&["cc", "dd"]),
        still(&["aa", "cc"]),
    ];
    assert_eq!(grouped(&all), Vec::<Vec<usize>>::new());
}

/// The same change once more is more: who saw it once has not seen it twice.
#[test]
fn a_change_seen_once_is_not_seen_twice() {
    let (once, twice) = (still(&["aa", "bb"]), still(&["aa", "aa"]));
    assert!(!once.shows(&twice));
    assert!(twice.shows(&still(&["aa"])));
    assert_eq!(grouped(&[once, twice]), Vec::<Vec<usize>>::new());
}

/// Spots that lie otherwise to each other than on the still looked at are not what was seen; the
/// whole elsewhere on the page is.
#[test]
fn what_was_seen_lies_the_same_to_each_other() {
    let seen = still(&["aa", "bb", "cc"]);
    let mut moved = still(&["bb", "cc"]);
    assert!(seen.shows(&moved));
    moved.spots[1].boxes[0][1] += 1;
    assert!(!seen.shows(&moved));
}

/// Hundreds of stills that share nearly everything are grouped in no time.
#[test]
fn hundreds_of_stills_with_many_spots_are_grouped_quickly() {
    let all: Vec<Comparison> = (0..300)
        .map(|n| {
            let words: Vec<String> = (0..99).map(|i| format!("{i:064}")).collect();
            let own = format!("own{n:061}");
            let mut all: Vec<&str> = words.iter().map(String::as_str).collect();
            all.push(&own);
            still(&all)
        })
        .collect();
    let started = std::time::Instant::now();
    assert_eq!(grouped(&all), Vec::<Vec<usize>>::new());
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
}

/// A comparison that does not say its spots (a film, a still of another size, one from an older
/// CLI, or none at all) never joins a group.
#[test]
fn a_still_that_does_not_say_its_change_never_joins() {
    let mut film = still(&["aa"]);
    film.still = false;
    let mut same = still(&["aa"]);
    same.verdict = Verdict::Same;
    let older = still(&[]);
    let seen = still(&["aa"]);
    assert!(!seen.shows(&older) && !older.shows(&seen) && !film.shows(&seen));
    let all = [
        seen,
        film.clone(),
        film,
        same.clone(),
        same,
        older.clone(),
        older,
    ];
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
    assert!(c.tint.is_none() && c.parts.is_empty() && c.spots.is_empty());
    let text = serde_json::to_string(&c).unwrap();
    for field in ["tint", "parts", "spots"] {
        assert!(!text.contains(field), "{text}");
    }
    let keyed = serde_json::to_value(still(&["aa"])).unwrap();
    assert_eq!(keyed["tint"], "fffeef");
    assert_eq!(
        keyed["spots"],
        serde_json::json!([{"change": "aa", "boxes": [[0, 0, 50, 20]]}])
    );
    assert_eq!(
        keyed["parts"],
        serde_json::json!([{"box": [0, 0, 50, 20], "key": "c0000c"}])
    );
}
