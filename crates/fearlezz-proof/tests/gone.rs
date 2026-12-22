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
            cases: &was,
            skipped: &was_skipped,
        },
        Named {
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
    for (was, is) in [("run 1732", "run 98451"), ("a 8f3c2a1b", "a 01d9e77f")] {
        assert_eq!(renamed(gone((&[was], &[]), (&[is], &[]))).len(), 1, "{was}");
    }
    // Fewer numbered cases are still fewer tests.
    let gone = gone((&["case 1", "case 2"], &[]), (&["case 1"], &[]));
    assert_eq!(gone.unwrap().lost, ["case 2"]);
}
