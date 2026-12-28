//! What was asked of a piece of work: what it is for, in at most [`MAX_PARTS`] parts, each
//! with the tests and pictures that should show it.
//!
//! The words are the agent's own, so they never count as proof and never block. Where a part
//! stands is not among them: [`Seen::part`] derives it from what the checks showed and what a
//! person said of the pictures, again whenever either moves. Only the agent says which test or
//! picture belongs to a part, so a reader is always shown that name beside the standing.
//!
//! A pull request carries the list as a block in its description ([`Asked::block`]), which
//! anyone who may edit the description can change: [`Asked::read`] takes only short, single
//! lines, and a page shows them as plain text.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::look::{Change, Item, Look};
use crate::review::{Picture, Standing as PictureStanding};
use crate::{Check, Ran, Verdict};

/// The most parts a list holds, dropped ones aside.
pub const MAX_PARTS: usize = 5;

/// The most parts read from a description, dropped ones too.
const MAX_READ: usize = 20;

/// The most links, or earlier words, read for one part.
pub const MAX_LINES: usize = 10;

/// The most characters of one text; a longer one is cut.
pub const MAX_TEXT: usize = 300;

/// The most pictures a page gets for one part: enough to open the first ones.
pub const MAX_PICTURES: usize = 20;

const OPEN: &str = "<!-- fearlezz asked -->";
const CLOSE: &str = "<!-- /fearlezz asked -->";

/// What was asked, in the agent's words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Asked {
    /// What the work is for, in one line.
    pub purpose: String,
    /// What should change, dropped parts too, in the order they were asked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
}

/// One part of what was asked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "AskedPart"))]
pub struct Part {
    /// What should change, in one line.
    pub text: String,
    /// What it said before, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub was: Vec<String>,
    /// Why it was dropped, when it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dropped: Option<String>,
    /// What the agent says should show it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
}

/// A check, and what in it should show a part.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "AskedLink"))]
pub struct Link {
    /// The check's id.
    pub check: String,
    /// The name of a test, with or without its class, or of a picture, in which `*` stands for
    /// any text. None names only the whole check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Where a part stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "AskedStanding"))]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    /// A test fails without the change and passes with it, or a person said a picture the
    /// change touched looks right.
    Shown,
    /// A picture the change touched waits for a person.
    Waits,
    /// What is linked passes, but does not tell the change from the base.
    Weak,
    /// Nothing is linked, or what is linked is not there, failed or did not run.
    Nothing,
}

impl Standing {
    /// Every standing, best first.
    pub const ALL: [Standing; 4] = [
        Standing::Shown,
        Standing::Waits,
        Standing::Weak,
        Standing::Nothing,
    ];

    /// The standing as people read it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Standing::Shown => "shown",
            Standing::Waits => "waits for your look",
            Standing::Weak => "weak",
            Standing::Nothing => "nothing shows this",
        }
    }
}

/// Where a part stands, with what each of its links showed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "AskedStands"))]
pub struct Stands {
    /// What they come to.
    pub standing: Standing,
    /// Each link, in the part's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<LinkStands>,
}

/// What one link showed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "AskedLinkStands"))]
pub struct LinkStands {
    /// The link.
    pub link: Link,
    /// Where it stands by itself.
    pub standing: Standing,
    /// Why, in a few words.
    pub why: String,
}

const NOT_ENDED: &str = "its check has not ended yet";
const NO_PROOF: &str = "a CI job ended without its proof";

/// What the runs of one head showed: what a part's links are looked up in.
#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    /// Every check's entry, a check on several platforms once for each.
    pub checks: &'a [&'a Check],
    /// Every comparison with the base commit.
    pub looks: &'a [&'a Look],
    /// Where review of the head's pictures stands; one it does not hold has no verdict yet.
    pub pictures: &'a [Picture],
    /// The checks that may still come out otherwise, also those another platform already has an
    /// entry of ([`crate::review::Evidence::pending`]).
    pub pending: &'a [&'a str],
    /// The checks a CI job ended without proving, also those another platform proved
    /// ([`crate::review::Evidence::lost`]).
    pub lost: &'a [&'a str],
    /// Whether more of the head's proof is still to come, so a check without an entry may only
    /// not have ended yet.
    pub going: bool,
}

/// What was asked as a work's page shows it: the agent's words, and where each part stands on
/// one head.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "AskedShown"))]
pub struct Shown {
    /// The head whose proof the parts stand on.
    pub head: String,
    /// What the work is for, in one line.
    pub purpose: String,
    /// Every part, dropped ones too, in the order they were asked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<ShownPart>,
}

/// One part of what was asked, as a work's page shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "AskedShownPart"))]
pub struct ShownPart {
    /// What should change, in one line.
    pub text: String,
    /// What it said before, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub was: Vec<String>,
    /// Why it was dropped, when it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dropped: Option<String>,
    /// Where it stands; none for a dropped part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stands: Option<Stands>,
    /// The first pictures its links name, as `check/name`, those to look at first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pictures: Vec<String>,
}

impl Shown {
    /// `asked` with where each part stands on what the runs of `head` showed.
    #[must_use]
    pub fn of(asked: &Asked, head: &str, seen: &Seen<'_>) -> Shown {
        let parts = asked.parts.iter().map(|part| ShownPart {
            text: part.text.clone(),
            was: part.was.clone(),
            dropped: part.dropped.clone(),
            stands: seen.part(part),
            pictures: seen.names(part),
        });
        Shown {
            head: head.to_owned(),
            purpose: asked.purpose.clone(),
            parts: parts.collect(),
        }
    }
}

impl Seen<'_> {
    /// Where `part` stands. A picture that waits outweighs a test that shows the part, since
    /// the agent said the picture shows it too; a linked check that failed, and a picture a
    /// person wants changed, outweigh both. While a linked check has not ended, which may still
    /// fail, no other shows the part. None for a dropped part, which asks for nothing.
    #[must_use]
    pub fn part(&self, part: &Part) -> Option<Stands> {
        if part.dropped.is_some() {
            return None;
        }
        let found: Vec<(LinkStands, bool)> = part
            .links
            .iter()
            .map(|link| {
                let (standing, why, against) = self.link(link);
                let stands = LinkStands {
                    link: link.clone(),
                    standing,
                    why,
                };
                (stands, against)
            })
            .collect();
        let any = |wanted: Standing| found.iter().any(|(l, _)| l.standing == wanted);
        let open = part.links.iter().any(|link| self.open(link).is_some());
        let against = found.iter().any(|(_, against)| *against);
        let standing = if against || (open && !any(Standing::Waits)) {
            Standing::Nothing
        } else {
            [Standing::Waits, Standing::Shown, Standing::Weak]
                .into_iter()
                .find(|s| any(*s))
                .unwrap_or(Standing::Nothing)
        };
        Some(Stands {
            standing,
            links: found.into_iter().map(|(l, _)| l).collect(),
        })
    }

    /// The first pictures the links of `part` name, as `check/name`: those to look at, in the
    /// order of the links, then the others. None for a dropped part.
    fn names(&self, part: &Part) -> Vec<String> {
        let links = part.links.iter().filter(|_| part.dropped.is_none());
        let named: Vec<(bool, String)> = links
            .filter_map(|link| Some((&link.check, link.name.as_ref()?)))
            .flat_map(|(check, name)| {
                let looks = self.looks.iter().filter(move |l| l.check == *check);
                looks
                    .flat_map(|l| &l.items)
                    .filter(move |i| fits(name, &i.name))
                    .map(move |i| (i.to_look_at(), format!("{check}/{}", i.name)))
            })
            .collect();
        let of = |wanted: bool| named.iter().filter(move |(look, _)| *look == wanted);
        let mut said = BTreeSet::new();
        of(true)
            .chain(of(false))
            .filter(|(_, key)| said.insert(key))
            .map(|(_, key)| key.clone())
            .take(MAX_PICTURES)
            .collect()
    }

    /// Where `link` stands, why, and whether it speaks against its part: its check failed, or
    /// a person wants its picture changed. Until its check ended with a proof everywhere it says
    /// only that, or that a picture waits already.
    fn link(&self, link: &Link) -> (Standing, String, bool) {
        let found = self.ended(link);
        match self.open(link) {
            Some(why) if !found.2 && found.0 != Standing::Waits => {
                (Standing::Nothing, why.into(), false)
            }
            _ => found,
        }
    }

    /// Why the check of `link` did not end everywhere with a proof: it may still come out
    /// otherwise, or come at all, or a CI job that was to prove it gave none.
    fn open(&self, link: &Link) -> Option<&'static str> {
        let check = link.check.as_str();
        if self.pending.contains(&check)
            || (self.going && !self.checks.iter().any(|c| c.id == check))
        {
            Some(NOT_ENDED)
        } else {
            self.lost.contains(&check).then_some(NO_PROOF)
        }
    }

    /// Where `link` stands by what ended, as [`Seen::link`] says it.
    fn ended(&self, link: &Link) -> (Standing, String, bool) {
        let entries: Vec<&Check> = self
            .checks
            .iter()
            .copied()
            .filter(|c| c.id == link.check)
            .collect();
        let nothing = |why: &str| (Standing::Nothing, why.to_owned(), false);
        let weak = |why: &str| (Standing::Weak, why.to_owned(), false);
        if entries.is_empty() {
            return nothing(if self.going {
                NOT_ENDED
            } else {
                "no such check ran"
            });
        }
        if entries.iter().any(|c| c.outcome == Ran::Failed) {
            return (Standing::Nothing, "its check failed".into(), true);
        }
        if entries.iter().all(|c| c.outcome == Ran::NotRun) {
            return nothing("its check did not run");
        }
        let Some(name) = &link.name else {
            return weak("it names only the whole check");
        };
        if let Some(found) = self.picture(&link.check, name) {
            return found;
        }
        if entries.iter().any(|c| c.unstable) {
            return weak("its check passed and failed on the same inputs");
        }
        self.test(&entries, name)
    }

    /// Where the test `name` of the passed check in `entries` stands. A name several tests
    /// share shows its part only when each of them does, since nothing says which was meant.
    fn test(&self, entries: &[&Check], name: &str) -> (Standing, String, bool) {
        let mut ran: Vec<&str> = Vec::new();
        let mut red: Vec<&str> = Vec::new();
        for check in entries {
            ran.extend(check.cases.iter().map(|c| c.name.as_str()));
            for shown in check.red.iter().filter(|r| r.verdict == Verdict::Red) {
                red.extend(shown.tests.iter().map(String::as_str));
            }
        }
        ran.extend(&red);
        ran.retain(|n| is_test(n, name));
        let (standing, why) = if ran.is_empty() {
            let only_counts = entries
                .iter()
                .any(|c| c.tests.is_some() && c.cases.is_empty());
            let takes_pictures = entries
                .iter()
                .any(|c| self.looks.iter().any(|l| l.check == c.id));
            if only_counts && !takes_pictures {
                (
                    Standing::Weak,
                    "its check does not name the tests that passed",
                )
            } else {
                (Standing::Nothing, "no test or picture has that name")
            }
        } else if ran.iter().all(|n| red.contains(n)) {
            (
                Standing::Shown,
                "it fails without the change and passes with it",
            )
        } else if ran.iter().any(|n| red.contains(n)) {
            (
                Standing::Weak,
                "several tests have that name, and not all fail without the change",
            )
        } else {
            let verdict = entries
                .iter()
                .find_map(|c| c.red.as_ref())
                .map(|r| r.verdict);
            let why = match verdict {
                None if entries.iter().all(|c| c.reused.is_some()) => {
                    "nothing its check reads changed"
                }
                None => "it never ran without the change",
                Some(Verdict::Red) => "it is not among the tests that fail only without the change",
                Some(Verdict::NotRed) => "it passes without the change too",
                Some(Verdict::Unbuilt) => "it does not build without the change",
                Some(Verdict::BaseFails) => "its check failed before the change too",
                Some(Verdict::New) => "its check is new, so there is no before",
                Some(Verdict::DidNotRun) => "its check could not run without the change",
            };
            (Standing::Weak, why)
        };
        (standing, why.to_owned(), false)
    }

    /// Where the pictures of `check` that `name` names stand together; None when it names none.
    fn picture(&self, check: &str, name: &str) -> Option<(Standing, String, bool)> {
        let named: Vec<&Item> = self
            .looks
            .iter()
            .filter(|l| l.check == check)
            .flat_map(|l| &l.items)
            .filter(|i| fits(name, &i.name))
            .collect();
        if named.is_empty() {
            return None;
        }
        // Review holds a picture once for each content it has, so two platforms that drew one
        // name differently are two to judge. One it does not hold has no verdict yet.
        let held: Vec<&Picture> = self
            .pictures
            .iter()
            .filter(|p| p.check == check && fits(name, &p.name))
            .collect();
        let count = |wanted| held.iter().filter(|p| p.standing == wanted).count();
        let unheld: BTreeSet<&str> = named
            .iter()
            .filter(|i| i.to_look_at() && !held.iter().any(|p| p.name == i.name))
            .map(|i| i.name.as_str())
            .collect();
        let pictures = |n: usize| crate::plural(n as u64, "picture");
        let (noted, waiting, right) = (
            count(PictureStanding::NeedsChange),
            count(PictureStanding::Waits) + unheld.len(),
            count(PictureStanding::LooksRight),
        );
        Some(if noted > 0 {
            let why = format!("a person wants {} changed", pictures(noted));
            (Standing::Nothing, why, true)
        } else if waiting > 0 {
            let why = format!("{} to look at", pictures(waiting));
            (Standing::Waits, why, false)
        } else if right > 0 {
            let why = format!("a person said looks right on {}", pictures(right));
            (Standing::Shown, why, false)
        } else if named.iter().all(|i| i.change == Change::Same) {
            let why = "it looks the same without the change".into();
            (Standing::Weak, why, false)
        } else {
            let why = "it differs too little, or too often, to ask for a look".into();
            (Standing::Weak, why, false)
        })
    }
}

/// Whether the test a report calls `reported` (`classname::name`, or the name alone) is `name`.
fn is_test(reported: &str, name: &str) -> bool {
    let (reported, name) = (plain(reported), plain(name));
    reported
        .strip_suffix(name.as_str())
        .is_some_and(|class| !name.is_empty() && (class.is_empty() || class.ends_with("::")))
}

/// Whether `name` fits `pattern`, in which `*` stands for any text.
fn fits(pattern: &str, name: &str) -> bool {
    let (pattern, name) = (plain(pattern), plain(name));
    let Some((first, rest)) = pattern.split_once('*') else {
        return pattern == name;
    };
    let Some(mut left) = name.strip_prefix(first) else {
        return false;
    };
    let mut parts = rest.split('*').peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return left.ends_with(part);
        }
        let Some((_, after)) = left.split_once(part) else {
            return false;
        };
        left = after;
    }
    true
}

impl Link {
    /// Reads `check` or `check: name`; None when it names no check.
    #[must_use]
    pub fn parse(text: &str) -> Option<Link> {
        let text = one_line(text);
        let (check, name) = match text.split_once(": ") {
            Some((check, name)) => (check.trim(), Some(name.trim())),
            None => (text.trim_end_matches(':'), None),
        };
        (!check.is_empty()).then(|| Link {
            check: check.to_owned(),
            name: name.filter(|n| !n.is_empty()).map(str::to_owned),
        })
    }
}

impl std::fmt::Display for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.name {
            Some(name) => write!(f, "{}: {name}", self.check),
            None => write!(f, "{}", self.check),
        }
    }
}

impl Part {
    /// A part that asks for `text`, with nothing linked yet.
    #[must_use]
    pub fn new(text: &str) -> Part {
        Part {
            text: one_line(text),
            was: Vec::new(),
            dropped: None,
            links: Vec::new(),
        }
    }
}

impl Asked {
    /// The list as a pull request's description holds it, between two comments GitHub hides.
    /// [`Asked::read`] reads it back.
    #[must_use]
    pub fn block(&self) -> String {
        let mut lines = vec![
            OPEN.to_owned(),
            "### What was asked, in the agent's words".into(),
            String::new(),
            format!("For: {}", inert(&self.purpose)),
            String::new(),
        ];
        for (i, part) in self.parts.iter().enumerate() {
            lines.push(format!("{}. {}", i + 1, inert(&part.text)));
            let was = part.was.iter();
            lines.extend(was.map(|w| format!("   - was: {}", inert(w))));
            let links = part.links.iter();
            lines.extend(links.map(|l| format!("   - see: `{}`", one_line(&l.to_string()))));
            let dropped = part.dropped.iter();
            lines.extend(dropped.map(|why| format!("   - dropped: {}", inert(why))));
        }
        lines.push(format!("{CLOSE}\n"));
        lines.join("\n")
    }

    /// The list in a pull request's description, when it holds a whole block that says what the
    /// work is for. Lines it does not know are left out, and so is what goes past the limits.
    #[must_use]
    pub fn read(description: &str) -> Option<Asked> {
        let mut lines = description
            .lines()
            .map(str::trim)
            .skip_while(|l| *l != OPEN)
            .skip(1);
        let mut inside = Vec::new();
        loop {
            match lines.next()? {
                CLOSE => break,
                line => inside.push(line),
            }
        }
        let mut purpose = None;
        let mut parts: Vec<Part> = Vec::new();
        for line in inside {
            if let Some(text) = line.strip_prefix("For:") {
                purpose.get_or_insert_with(|| one_line(text));
            } else if let Some(text) = numbered(line) {
                parts.push(Part::new(text));
            } else if let Some(part) = parts.last_mut() {
                if let Some(was) = line.strip_prefix("- was:") {
                    part.was.push(one_line(was));
                } else if let Some(why) = line.strip_prefix("- dropped:") {
                    part.dropped = Some(one_line(why));
                } else if let Some(link) = line.strip_prefix("- see:") {
                    let link = link.trim();
                    let bare = link.strip_prefix('`').and_then(|l| l.strip_suffix('`'));
                    part.links.extend(Link::parse(bare.unwrap_or(link)));
                }
                part.was.truncate(MAX_LINES);
                part.links.truncate(MAX_LINES);
            }
        }
        let mut open = 0;
        parts.retain(|p| {
            if p.text.is_empty() {
                return false;
            }
            open += usize::from(p.dropped.is_none());
            p.dropped.is_some() || open <= MAX_PARTS
        });
        parts.truncate(MAX_READ);
        Some(Asked {
            purpose: purpose.filter(|p| !p.is_empty())?,
            parts,
        })
    }
}

/// `text` on one line as a description shows it: a zero width space keeps GitHub from taking
/// `<T>` for a tag, `@name` for a person to notify and `#12` for a link. Reading drops it.
fn inert(text: &str) -> String {
    let mut shown = String::new();
    for c in one_line(text).chars() {
        shown.push(c);
        if matches!(c, '<' | '@' | '#') {
            shown.push('\u{200b}');
        }
    }
    shown
}

/// The text of a numbered list's item, `1. text`; empty for one whose text was deleted, whose
/// lines must not count for the item before it.
fn numbered(line: &str) -> Option<&str> {
    let (number, text) = line.split_once('.')?;
    let text = if text.is_empty() {
        text
    } else {
        text.strip_prefix(' ')?
    };
    (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some(text)
}

/// `text` on one line, without characters that hide or reorder what a person reads: controls,
/// zero width characters, marks of direction, soft hyphens and invisible tags.
#[must_use]
pub fn plain(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut shown = words.join(" ");
    shown.retain(|c| {
        !c.is_control()
            && !matches!(
                c,
                '\u{ad}'
                    | '\u{61c}'
                    | '\u{200b}'..='\u{200f}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{feff}'
                    | '\u{e0000}'..='\u{e007f}'
            )
    });
    shown
}

/// `text` as [`plain`] reads it, cut to [`MAX_TEXT`] characters.
fn one_line(text: &str) -> String {
    let mut shown = plain(text);
    if let Some((end, _)) = shown.char_indices().nth(MAX_TEXT) {
        shown.truncate(end);
        shown.push('…');
    }
    shown
}
