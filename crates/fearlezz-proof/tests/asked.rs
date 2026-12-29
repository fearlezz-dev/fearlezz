//! What was asked of a piece of work: where each part stands by what the checks showed, and the
//! block a pull request's description carries it in.

use fearlezz_proof::asked::{Asked, Link, MAX_PARTS, MAX_PICTURES, Part, Seen, Shown, Standing};
use fearlezz_proof::look::{Change, Item, Look};
use fearlezz_proof::review::{Picture, Standing as PictureStanding};
use fearlezz_proof::{Case, Check, Ran, Red, Verdict};

fn check(id: &str) -> Check {
    serde_json::from_value(serde_json::json!({
        "id": id, "run": "true", "stage": "working", "outcome": "passed", "seconds": 1.0,
    }))
    .unwrap()
}

fn case(name: &str) -> Case {
    Case {
        name: name.into(),
        file: None,
        failed: false,
        flaky: false,
        output: None,
    }
}

fn red(verdict: Verdict, tests: &[&str]) -> Red {
    Red {
        verdict,
        files: vec!["tests/a.rs".into()],
        tests: tests.iter().map(|t| (*t).to_owned()).collect(),
        why: None,
        blocks: false,
        log: None,
    }
}

fn look(id: &str, items: &[(&str, Change)]) -> Look {
    let items: Vec<Item> = items
        .iter()
        .map(|(name, change)| {
            serde_json::from_value(serde_json::json!({
                "name": name, "kind": "still", "change": change, "summary": "",
            }))
            .unwrap()
        })
        .collect();
    serde_json::from_value(serde_json::json!({
        "check": id, "base_commit": "b", "base_result": "passed", "items": items,
    }))
    .unwrap()
}

fn picture(check: &str, name: &str, standing: PictureStanding) -> Picture {
    Picture {
        check: check.into(),
        name: name.into(),
        key: "k".into(),
        standing,
        verdict: None,
        changed_since: None,
        unstable: false,
        early: false,
    }
}

fn part(links: &[&str]) -> Part {
    Part {
        links: links.iter().filter_map(|l| Link::parse(l)).collect(),
        ..Part::new("a part")
    }
}

/// Where a part with `links` stands, and why each link stands where it does.
fn stands(
    checks: &[Check],
    looks: &[Look],
    pictures: &[Picture],
    links: &[&str],
) -> (Standing, Vec<String>) {
    let checks: Vec<&Check> = checks.iter().collect();
    let looks: Vec<&Look> = looks.iter().collect();
    let seen = Seen {
        checks: &checks,
        looks: &looks,
        pictures,
        pending: &[],
        lost: &[],
        going: false,
    };
    let stands = seen.part(&part(links)).unwrap();
    let why = stands.links.into_iter().map(|l| l.why).collect();
    (stands.standing, why)
}

const SHARE: &str = "slash::does nothing on a share link";

#[test]
fn a_test_that_fails_without_the_change_shows_a_part_by_its_name_with_or_without_its_class() {
    let mut tests = check("page");
    tests.tests = Some(2);
    tests.cases = vec![case(SHARE), case("slash::opens the palette")];
    tests.red = Some(red(Verdict::Red, &[SHARE]));
    let at = |link: &str| stands(std::slice::from_ref(&tests), &[], &[], &[link]);
    for link in [
        "page: does nothing on a share link",
        "page: slash::does nothing on a share link",
    ] {
        assert_eq!(at(link).0, Standing::Shown, "{link}");
    }
    // The end of a name is another test, and one that passed on both shows nothing new.
    assert_eq!(at("page: share link").0, Standing::Nothing);
    assert_eq!(at("page: opens the palette").0, Standing::Weak);
}

#[test]
fn a_name_several_tests_share_shows_a_part_only_when_each_fails_without_the_change() {
    let mut tests = check("page");
    tests.cases = vec![case("a::renders"), case("b::renders")];
    tests.red = Some(red(Verdict::Red, &["a::renders"]));
    let at = |t: &Check, link| stands(std::slice::from_ref(t), &[], &[], &[link]).0;
    assert_eq!(at(&tests, "page: renders"), Standing::Weak);
    assert_eq!(at(&tests, "page: a::renders"), Standing::Shown);
    tests.red = Some(red(Verdict::Red, &["a::renders", "b::renders"]));
    assert_eq!(at(&tests, "page: renders"), Standing::Shown);
}

#[test]
fn a_test_that_does_not_tell_the_change_from_the_base_is_weak() {
    for (verdict, said) in [
        (None, "it never ran without the change"),
        (Some(Verdict::NotRed), "it passes without the change too"),
        (
            Some(Verdict::Unbuilt),
            "it does not build without the change",
        ),
        (
            Some(Verdict::BaseFails),
            "its check failed before the change too",
        ),
        (
            Some(Verdict::New),
            "its check is new, so there is no before",
        ),
        (
            Some(Verdict::DidNotRun),
            "its check could not run without the change",
        ),
    ] {
        let mut tests = check("tests");
        tests.tests = Some(1);
        tests.cases = vec![case("a")];
        // Tests that pass on both are named too, and never show a part.
        tests.red = verdict.map(|v| red(v, &["a"]));
        let (standing, why) = stands(&[tests], &[], &[], &["tests: a"]);
        assert_eq!(standing, Standing::Weak, "{verdict:?}");
        assert_eq!(why, [said]);
    }
    let mut reused = check("tests");
    reused.cases = vec![case("a")];
    reused.reused = Some("the base's CI".into());
    let (standing, why) = stands(&[reused], &[], &[], &["tests: a"]);
    assert_eq!(standing, Standing::Weak);
    assert_eq!(why, ["nothing its check reads changed"]);
}

#[test]
fn an_unstable_check_shows_no_part_by_a_test_and_hides_no_picture() {
    let mut unstable = check("look");
    unstable.unstable = true;
    unstable.cases = vec![case("a")];
    unstable.red = Some(red(Verdict::Red, &["a"]));
    let checks = [unstable];
    let looks = [look("look", &[("home", Change::Changed)])];
    assert_eq!(stands(&checks, &looks, &[], &["look: a"]).0, Standing::Weak);
    assert_eq!(
        stands(&checks, &looks, &[], &["look: home"]).0,
        Standing::Waits
    );
}

#[test]
fn a_picture_two_platforms_drew_differently_is_shown_once_both_look_right() {
    let checks = [check("look"), check("look")];
    let looks = [
        look("look", &[("home", Change::Changed)]),
        look("look", &[("home", Change::Changed)]),
    ];
    let right = picture("look", "home", PictureStanding::LooksRight);
    let waits = picture("look", "home", PictureStanding::Waits);
    let link = ["look: home"];
    for said in [[right.clone(), waits.clone()], [waits, right.clone()]] {
        assert_eq!(stands(&checks, &looks, &said, &link).0, Standing::Waits);
    }
    let said = [right.clone(), right];
    assert_eq!(stands(&checks, &looks, &said, &link).0, Standing::Shown);
}

#[test]
fn a_flaky_picture_is_weak_and_not_called_the_same() {
    let mut looks = [look("look", &[("home", Change::Changed)])];
    looks[0].items[0].flaky = true;
    let (standing, why) = stands(&[check("look")], &looks, &[], &["look: home"]);
    assert_eq!(standing, Standing::Weak);
    assert!(!why[0].contains("the same"), "{why:?}");
}

#[test]
fn a_check_that_only_counts_its_tests_or_is_named_whole_is_weak() {
    let mut tests = check("tests");
    tests.tests = Some(1084);
    tests.red = Some(red(Verdict::Red, &[]));
    let (standing, why) = stands(std::slice::from_ref(&tests), &[], &[], &["tests: closes"]);
    assert_eq!(standing, Standing::Weak);
    assert_eq!(why, ["its check does not name the tests that passed"]);
    let (standing, why) = stands(&[tests], &[], &[], &["tests"]);
    assert_eq!(standing, Standing::Weak);
    assert_eq!(why, ["it names only the whole check"]);
}

#[test]
fn nothing_shows_a_part_without_a_link_or_whose_link_finds_nothing() {
    let mut away = check("away");
    away.outcome = Ran::NotRun;
    let checks = [check("fmt"), away];
    for links in [&[][..], &["gone: a"], &["away: a"], &["fmt: a"]] {
        assert_eq!(
            stands(&checks, &[], &[], links).0,
            Standing::Nothing,
            "{links:?}"
        );
    }
}

#[test]
fn a_changed_picture_waits_until_a_person_says_it_looks_right() {
    let checks = [check("look")];
    let looks = [look(
        "look",
        &[
            ("desktop/shared/dark", Change::Changed),
            ("mobile/shared/dark", Change::New),
            ("mobile/board/dark", Change::Changed),
            ("mobile/home/dark", Change::Same),
        ],
    )];
    let link = ["look: */shared/*"];
    let right = |name| picture("look", name, PictureStanding::LooksRight);
    let (standing, why) = stands(&checks, &looks, &[], &link);
    assert_eq!(standing, Standing::Waits);
    assert_eq!(why, ["2 pictures to look at"]);
    // One of the two is not enough, and the board's picture is no part of it.
    let mut said = vec![right("desktop/shared/dark")];
    assert_eq!(stands(&checks, &looks, &said, &link).0, Standing::Waits);
    said.push(right("mobile/shared/dark"));
    assert_eq!(stands(&checks, &looks, &said, &link).0, Standing::Shown);
    // A picture that did not change shows no change, whatever else did.
    let same = ["look: mobile/home/dark"];
    assert_eq!(stands(&checks, &looks, &said, &same).0, Standing::Weak);
}

#[test]
fn a_failed_check_and_a_picture_to_change_outweigh_what_shows_a_part() {
    let mut tests = check("tests");
    tests.cases = vec![case("a")];
    tests.red = Some(red(Verdict::Red, &["a"]));
    let looks = [look("look", &[("home", Change::Changed)])];
    let links = ["tests: a", "look: home"];
    let checks = [tests.clone(), check("look")];
    // The picture the agent linked too still waits.
    assert_eq!(stands(&checks, &looks, &[], &links).0, Standing::Waits);
    let noted = [picture("look", "home", PictureStanding::NeedsChange)];
    assert_eq!(stands(&checks, &looks, &noted, &links).0, Standing::Nothing);
    // It passed on one platform and failed on another.
    let mut failed = tests.clone();
    failed.outcome = Ran::Failed;
    let both = [tests.clone(), failed];
    assert_eq!(stands(&both, &[], &[], &links).0, Standing::Nothing);
    // A link that finds nothing takes nothing from one that shows the part.
    let (standing, why) = stands(&[tests], &[], &[], &["tests: a", "tests: typo"]);
    assert_eq!(standing, Standing::Shown);
    assert_eq!(why.len(), 2);
}

#[test]
fn a_dropped_part_stands_nowhere() {
    let seen = Seen {
        checks: &[],
        looks: &[],
        pictures: &[],
        pending: &[],
        lost: &[],
        going: false,
    };
    let dropped = Part {
        dropped: Some("too big".into()),
        ..part(&[])
    };
    assert_eq!(seen.part(&dropped), None);
}

fn asked() -> Asked {
    Asked {
        purpose: "A share link leads nowhere else".into(),
        parts: vec![
            Part {
                was: vec!["The bar is empty".into()],
                ..Part {
                    text: "The bar names only Fearlezz and Live".into(),
                    ..part(&["look: */shared/*", "page: does `/` nothing"])
                }
            },
            Part {
                dropped: Some("it needs its own change".into()),
                ..Part::new("The link ends after a day")
            },
        ],
    }
}

#[test]
fn a_description_carries_the_list_and_reads_back_the_same() {
    let block = asked().block();
    // GitHub keeps what a person edits there with CRLF line ends.
    let description = format!("## Why\n\n1. not a part\n\n{block}\nFor: nobody\n");
    assert_eq!(Asked::read(&description), Some(asked()));
    let crlf = description.replace('\n', "\r\n");
    assert_eq!(Asked::read(&crlf), Some(asked()));
}

#[test]
fn a_description_shows_the_words_without_tags_mentions_or_links_in_them() {
    let asked = Asked {
        purpose: "Vec<String> for @someone, as in #12".into(),
        parts: vec![Part::new("Returns Vec<String>")],
    };
    let block = asked.block();
    for live in ["<String>", "@someone", "#12"] {
        assert!(!block.contains(live), "{live}: {block}");
    }
    assert_eq!(Asked::read(&block), Some(asked));
}

#[test]
fn a_description_without_a_whole_block_has_no_list() {
    let block = asked().block();
    let unclosed = block.replace("<!-- /fearlezz asked -->", "");
    let purposeless = block.replace("For: ", "");
    for description in ["", "For: x\n1. y", &unclosed, &purposeless] {
        assert_eq!(Asked::read(description), None, "{description}");
    }
}

#[test]
fn a_description_anyone_may_edit_reads_only_short_plain_lines() {
    let long = "x".repeat(5000);
    let mut asked = asked();
    asked.purpose = format!("up\u{202e}down {long}");
    asked.parts = (0..200)
        .map(|n| Part {
            dropped: (n % 2 == 0).then(|| "no".to_owned()),
            links: vec![Link::parse("tests: a").unwrap(); 100],
            ..Part::new(&format!("part {n}"))
        })
        .collect();
    let read = Asked::read(&asked.block()).unwrap();
    assert!(read.purpose.starts_with("updown x"));
    assert!(read.purpose.chars().count() < 400);
    let open = read.parts.iter().filter(|p| p.dropped.is_none()).count();
    assert_eq!((open, read.parts.len()), (MAX_PARTS, 20));
    assert!(read.parts.iter().all(|p| p.links.len() == 10));
}

#[test]
fn a_part_dropped_without_a_reason_stays_dropped() {
    let mut asked = asked();
    asked.parts[1].dropped = Some(String::new());
    assert_eq!(Asked::read(&asked.block()), Some(asked));
}

#[test]
fn what_stood_under_a_part_whose_text_was_deleted_never_moves_to_the_part_above() {
    let read = Asked::read(
        "<!-- fearlezz asked -->\nFor: x\n1. kept\n2. \n   - see: `tests: a`\n   - dropped: no\n\
         <!-- /fearlezz asked -->",
    )
    .unwrap();
    assert_eq!(read.parts, [Part::new("kept")]);
}

#[test]
fn a_test_name_is_found_however_its_spaces_are_written() {
    let mut tests = check("page");
    tests.cases = vec![case("list::shows  two")];
    tests.red = Some(red(Verdict::Red, &["list::shows  two"]));
    let found = stands(&[tests], &[], &[], &["page: shows  two"]);
    assert_eq!(found.0, Standing::Shown);
}

#[test]
fn a_check_that_did_not_end_yet_is_not_called_missing() {
    let ended = check("page");
    let why = |going| {
        let seen = Seen {
            checks: &[&ended],
            looks: &[],
            pictures: &[],
            pending: &[],
            lost: &[],
            going,
        };
        let stands = seen.part(&part(&["unit: saves"])).unwrap();
        assert_eq!(stands.standing, Standing::Nothing);
        stands.links[0].why.clone()
    };
    assert_eq!(why(true), "its check has not ended yet");
    assert_eq!(why(false), "no such check ran");
}

#[test]
fn a_check_a_ci_job_ended_without_proving_shows_nothing() {
    let mut tests = check("page");
    tests.red = Some(red(Verdict::Red, &["a"]));
    let mut failed = tests.clone();
    failed.outcome = Ran::Failed;
    let shot = look("look", &[("home", Change::Changed)]);
    let look_check = check("look");
    let right = [picture("look", "home", PictureStanding::LooksRight)];
    let stands = |checks: &[&Check], pictures: &[Picture], lost: &[&str], links: &[&str]| {
        let seen = Seen {
            checks,
            looks: &[&shot],
            pictures,
            pending: &[],
            lost,
            going: false,
        };
        let stands = seen.part(&part(links)).unwrap();
        (stands.standing, stands.links[0].why.clone())
    };
    let no_proof = (
        Standing::Nothing,
        "a CI job ended without its proof".to_owned(),
    );
    assert_eq!(stands(&[&tests], &[], &["page"], &["page: a"]), no_proof);
    assert_eq!(
        stands(&[&look_check], &right, &["look"], &["look: home"]),
        no_proof
    );
    assert_eq!(stands(&[], &[], &["page"], &["page: a"]), no_proof);
    // Another link does not show the part for it.
    let both = [&tests, &look_check];
    let links = ["page: a", "look: home"];
    assert_eq!(stands(&both, &right, &["page"], &links), no_proof);
    // What is lost of another check takes nothing away, and a failure or a picture that waits
    // is said as it is.
    let of = |checks: &[&Check], lost: &str, link: &str| stands(checks, &[], &[lost], &[link]);
    assert_eq!(of(&[&tests], "other", "page: a").0, Standing::Shown);
    let (standing, why) = of(&[&tests, &failed], "page", "page: a");
    assert_eq!(
        (standing, why.as_str()),
        (Standing::Nothing, "its check failed")
    );
    assert_eq!(of(&[&look_check], "look", "look: home").0, Standing::Waits);
}

#[test]
fn a_check_still_running_on_another_platform_shows_nothing_yet() {
    let mut tests = check("page");
    tests.red = Some(red(Verdict::Red, &["a"]));
    let mut failed = tests.clone();
    failed.outcome = Ran::Failed;
    let shot = look("look", &[("home", Change::Changed)]);
    let look_check = check("look");
    let noted = [picture("look", "home", PictureStanding::LooksRight)];
    let stands = |checks: &[&Check], pictures: &[Picture], pending: &[&str], link: &str| {
        let seen = Seen {
            checks,
            looks: &[&shot],
            pictures,
            pending,
            lost: &[],
            going: true,
        };
        let stands = seen.part(&part(&[link])).unwrap();
        (stands.standing, stands.links[0].why.clone())
    };
    let yet = (Standing::Nothing, "its check has not ended yet".to_owned());
    assert_eq!(stands(&[&tests], &[], &["page"], "page: a"), yet);
    assert_eq!(stands(&[&tests], &[], &["page"], "page"), yet);
    assert_eq!(stands(&[&look_check], &noted, &["look"], "look: home"), yet);
    // Another check's run takes nothing away, and what already speaks against it, or already
    // waits for a person, does not wait for the rest.
    let shown = stands(&[&tests], &[], &["other"], "page: a").0;
    assert_eq!(shown, Standing::Shown);
    let (standing, why) = stands(&[&tests, &failed], &[], &["page"], "page: a");
    assert_eq!(
        (standing, why.as_str()),
        (Standing::Nothing, "its check failed")
    );
    let waits = stands(&[&look_check], &[], &["look"], "look: home").0;
    assert_eq!(waits, Standing::Waits);
    // A test only the other platform has is not called missing.
    assert_eq!(stands(&[&tests], &[], &["page"], "page: other"), yet);
    // What one link shows is not said while another's check may still speak against it.
    let of = |pending: &[&str]| {
        let seen = Seen {
            checks: &[&tests, &look_check],
            looks: &[],
            pictures: &[],
            pending,
            lost: &[],
            going: true,
        };
        seen.part(&part(&["page: a", "look"])).unwrap().standing
    };
    assert_eq!(of(&["look"]), Standing::Nothing);
    assert_eq!(of(&[]), Standing::Shown);
    // Nor while the other's check has no entry at all yet, which counts once CI ended.
    let of = |going| {
        let seen = Seen {
            checks: &[&tests],
            looks: &[],
            pictures: &[],
            pending: &[],
            lost: &[],
            going,
        };
        seen.part(&part(&["page: a", "look"])).unwrap().standing
    };
    assert_eq!(of(true), Standing::Nothing);
    assert_eq!(of(false), Standing::Shown);
}

#[test]
fn a_page_gets_every_part_with_where_it_stands_and_the_pictures_to_open() {
    let checks = [check("look")];
    let drawn = look(
        "look",
        &[
            ("card/shared/light.png", Change::Same),
            ("card/shared/dark.png", Change::Changed),
            ("card/own/dark.png", Change::Changed),
        ],
    );
    let seen = Seen {
        checks: &[&checks[0]],
        looks: &[&drawn],
        pictures: &[],
        pending: &[],
        lost: &[],
        going: false,
    };
    let shown = Shown::of(&asked(), "abc", &seen);
    assert_eq!(shown.head, "abc");
    assert_eq!(shown.purpose, asked().purpose);
    let [open, dropped] = shown.parts.as_slice() else {
        panic!("{shown:#?}")
    };
    assert_eq!(open.was, ["The bar is empty"]);
    assert_eq!(open.stands.as_ref().unwrap().standing, Standing::Waits);
    // The one to look at first, then the one that stayed the same; never one it does not name.
    assert_eq!(
        open.pictures,
        ["look/card/shared/dark.png", "look/card/shared/light.png"]
    );
    assert_eq!(dropped.dropped.as_deref(), Some("it needs its own change"));
    assert_eq!((&dropped.stands, dropped.pictures.len()), (&None, 0));
}

#[test]
fn a_part_that_names_every_picture_sends_only_the_first_few() {
    let names: Vec<String> = (0..200).map(|i| format!("{i}.png")).collect();
    let items: Vec<(&str, Change)> = names.iter().map(|n| (n.as_str(), Change::New)).collect();
    let drawn = look("look", &items);
    let seen = Seen {
        checks: &[&check("look")],
        looks: &[&drawn, &drawn],
        pictures: &[],
        pending: &[],
        lost: &[],
        going: false,
    };
    let list = Asked {
        purpose: "All".into(),
        parts: vec![part(&["look: *", "look: 1.png"])],
    };
    let shown = Shown::of(&list, "abc", &seen);
    assert_eq!(shown.parts[0].pictures.len(), MAX_PICTURES);
}
