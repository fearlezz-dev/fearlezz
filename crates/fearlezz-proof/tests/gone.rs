//! Which tests count as gone since the base commit, and which as renamed.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

use fearlezz_proof::Case;
use fearlezz_proof::gone::{Gone, Named};

fn cases(names: &[&str]) -> Vec<Case> {
    names
        .iter()
        .map(|name| Case {
            name: (*name).into(),
            file: None,
            failed: false,
            flaky: false,
            output: None,
        })
        .collect()
}

/// What is gone from `before` to `now`, each the tests that ran and those skipped.
fn gone(before: (&[&str], &[&str]), now: (&[&str], &[&str])) -> Option<Gone> {
    let strings = |names: &[&str]| -> Vec<String> { names.iter().map(|n| (*n).into()).collect() };
    let (was, was_skipped) = (cases(before.0), strings(before.1));
    let (is, is_skipped) = (cases(now.0), strings(now.1));
    Gone::of(
        Named {
            count: Some(u64::try_from(was.len()).unwrap()),
            cases: &was,
            skipped: &was_skipped,
        },
        Named {
            count: Some(u64::try_from(is.len()).unwrap()),
            cases: &is,
            skipped: &is_skipped,
        },
    )
}

fn renamed(gone: Option<Gone>) -> Vec<(String, String)> {
    gone.unwrap_or_default()
        .renamed
        .into_iter()
        .map(|r| (r.from, r.to))
        .collect()
}

#[test]
fn a_run_that_names_no_test_says_nothing_of_what_ran() {
    assert_eq!(gone((&["adds"], &[]), (&[], &[])), None);
    assert_eq!(gone((&[], &[]), (&["adds"], &[])), None);
}

#[test]
fn a_test_that_was_skipped_before_is_not_new_so_no_lost_one_counts_as_it() {
    let gone = gone(
        (&["the_page_shows_an_item"], &["the_page_shows_any_item"]),
        (&["the_page_shows_any_item"], &[]),
    );
    assert_eq!(gone.unwrap().lost, ["the_page_shows_an_item"]);
}

#[test]
fn a_test_that_moved_goes_before_one_that_is_only_alike() {
    let gone = gone(
        (&["shop::the_page_shows_items"], &[]),
        (
            &["cart::the_page_shows_items", "shop::the_page_shows_item"],
            &[],
        ),
    );
    let pair = |from: &str, to: &str| (from.to_string(), to.to_string());
    assert_eq!(
        renamed(gone),
        [pair(
            "shop::the_page_shows_items",
            "cart::the_page_shows_items"
        )]
    );
}

#[test]
fn a_number_in_a_name_may_be_another_one() {
    for (was, is) in [
        ("run 1732", "run 98451"),
        ("a 8f3c2a1b", "a 01d9e77f"),
        (
            "id 3f2504e0-4f89-11d3-9a0c-0305e82c3301",
            "id 9b1deb4d-3b7d-4bad-9bdd-2b0d7b3dcb6d",
        ),
    ] {
        assert_eq!(renamed(gone((&[was], &[]), (&[is], &[]))).len(), 1, "{was}");
    }
    // Fewer numbered cases are still fewer tests.
    let gone = gone((&["case 1", "case 2"], &[]), (&["case 1"], &[]));
    assert_eq!(gone.unwrap().lost, ["case 2"]);
}

/// A runner whose output another program's cuts into names fewer tests than it counts.
#[test]
fn a_run_that_names_fewer_tests_than_it_counts_is_not_compared() {
    let (all, one) = (cases(&["adds", "parses"]), cases(&["parses"]));
    let named = |cases, count| Named {
        count: Some(count),
        cases,
        skipped: &[],
    };
    assert_eq!(Gone::of(named(&all, 2), named(&one, 2)), None);
    assert_eq!(Gone::of(named(&all, 3), named(&one, 1)), None);
    assert!(Gone::of(named(&all, 2), named(&one, 1)).is_some());
}

#[test]
fn the_same_name_elsewhere_goes_before_one_with_another_number() {
    let gone = gone((&["a::case 1", "a::case 2"], &[]), (&["b::case 2"], &[])).unwrap();
    assert_eq!(gone.lost, ["a::case 1"]);
    assert_eq!(gone.renamed.len(), 1);
}

/// A doc test is named by its line, which any edit above it moves.
#[test]
fn a_test_whose_number_changed_as_it_was_skipped_is_skipped() {
    let gone = gone(
        (&["src/lib.rs - adds (line 12)", "parses"], &[]),
        (&["parses"], &["src/lib.rs - adds (line 14)"]),
    )
    .unwrap();
    assert_eq!(gone.skipped, ["src/lib.rs - adds (line 12)"]);
    assert_eq!(gone.lost, [""; 0]);
}

/// Two examples of one item, one of them skipped, and an edit above both: nothing changed.
#[test]
fn a_test_that_only_moved_beside_a_skipped_one_is_not_skipped() {
    let doc = |n: usize| format!("src/lib.rs - adds (line {n})");
    for (skipped_before, now) in [(vec![doc(30)], doc(32)), (Vec::new(), doc(20))] {
        let skipped: Vec<&str> = skipped_before.iter().map(String::as_str).collect();
        let gone = gone((&[&doc(12)], &skipped), (&[&doc(14)], &[&now])).unwrap();
        assert_eq!((gone.lost.len(), gone.skipped.len()), (0, 0), "{gone:?}");
        assert_eq!(gone.renamed.len(), 1);
    }
}

#[test]
fn the_one_that_is_gone_is_named_and_not_the_one_that_moved() {
    let gone = gone(
        (&["a.rs - A::new (line 12)", "b.rs - B::new (line 14)"], &[]),
        (&["a.rs - A::new (line 14)"], &[]),
    )
    .unwrap();
    assert_eq!(gone.lost, ["b.rs - B::new (line 14)"]);
}

/// The lines moved by just as much as the two examples are apart, so one has the other's name.
#[test]
fn numbers_that_shift_onto_each_other_warn_of_nothing() {
    for (before, now) in [
        (
            (vec!["adds (line 14)"], "adds (line 12)"),
            (vec!["adds (line 16)"], "adds (line 14)"),
        ),
        (
            (vec!["adds (line 12)"], "adds (line 14)"),
            (vec!["adds (line 14)"], "adds (line 16)"),
        ),
        (
            (vec!["t[0]", "t[2]"], "t[1]"),
            (vec!["t[0]", "t[1]", "t[3]"], "t[2]"),
        ),
    ] {
        let gone = gone((&before.0, &[before.1]), (&now.0, &[now.1])).unwrap_or_default();
        assert_eq!((gone.lost.len(), gone.skipped.len()), (0, 0), "{gone:?}");
    }
}

#[test]
fn a_numbered_test_that_is_skipped_as_another_comes_is_skipped() {
    let gone = gone((&["case 1"], &[]), (&["case 2"], &["case 1"])).unwrap();
    assert_eq!(gone.skipped, ["case 1"]);
    assert_eq!(gone.renamed, []);
}

#[test]
fn a_test_that_moved_or_got_a_new_name_as_it_was_skipped_is_skipped() {
    for to in ["cart::adds_an_item", "shop::adds_any_item"] {
        let gone = gone((&["shop::adds_an_item", "k"], &[]), (&["k"], &[to])).unwrap();
        assert_eq!(gone.skipped, ["shop::adds_an_item"], "{to}");
        assert_eq!(gone.lost, [""; 0]);
    }
}

#[test]
fn an_address_in_a_name_is_a_number() {
    let gone = gone((&["t::a[0xab1cd2ef]"], &[]), (&["t::a[0xfa9db8ce]"], &[]));
    assert_eq!(renamed(gone).len(), 1);
}

/// What is the same is only the values both ran with.
#[test]
fn another_test_with_the_same_parameters_is_no_new_name() {
    for (was, is) in [
        ("net::test_connect[::1]", "net::test_ping[::1]"),
        ("FooTest::[1] 5, 6", "BarTest::[1] 8, 9"),
    ] {
        let gone = gone((&[was], &[]), (&[is], &[])).unwrap();
        assert_eq!(gone.lost, [was]);
    }
}

/// Tens of thousands of cases of one test that moved must not hold up the run.
#[test]
fn a_very_large_suite_that_moved_is_paired_at_once() {
    let names = |class: &str| -> Vec<String> {
        (0..40_000).map(|n| format!("{class}::case {n}")).collect()
    };
    let (was, is) = (names("a"), names("b"));
    let was: Vec<&str> = was.iter().map(String::as_str).collect();
    let is: Vec<&str> = is.iter().map(String::as_str).collect();
    let started = std::time::Instant::now();
    let gone = gone((&was, &[]), (&is, &[])).unwrap();
    assert_eq!((gone.renamed.len(), gone.lost.len()), (40_000, 0));
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
}
