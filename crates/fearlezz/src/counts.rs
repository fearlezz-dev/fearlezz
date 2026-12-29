//! Test counts: how many tests a check ran, read from what its test runner wrote. A check with
//! a reader that ran no tests fails, so a test command that proves nothing cannot pass.
//!
//! Two readers cover every runner: JUnit reports, which most runners write, and a pattern for
//! the summary line a runner prints. The language pieces set the right one.

use std::collections::HashMap;

use anyhow::{Context as _, Result, bail};
use fearlezz_proof::floor::Change;
use quick_xml::events::{BytesStart, Event};
use regex::Regex;

use crate::read::{Glob, Run, Source, Xml};

/// Where a check's test runner says how many tests ran.
#[derive(Clone)]
pub(crate) enum Reader {
    /// The test cases, not skipped, in the JUnit reports matching the glob that this run wrote.
    Junit(Glob),
    /// The tests a pattern finds in the output: the numbers it captures, or one per match;
    /// and the failed, passed and skipped tests other patterns name, each by its first
    /// capture.
    Count {
        count: Regex,
        failed: Option<Regex>,
        passed: Option<Regex>,
        skipped: Option<Regex>,
    },
}

/// What a runner said of its tests, `count` how many ran.
pub(crate) struct Counted<N> {
    pub count: N,
    /// The cases that ran and it named.
    pub cases: Vec<Case>,
    /// The names of those it skipped.
    pub skipped: Vec<String>,
    /// How each report that is not whole breaks off: what comes after is not in the rest here.
    pub unread: Vec<String>,
}

/// Only what was written, since this is part of a check's key.
impl std::fmt::Debug for Reader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reader::Junit(glob) => f.debug_tuple("Junit").field(glob).finish(),
            Reader::Count {
                count,
                failed,
                passed,
                skipped,
            } => {
                let mut tuple = f.debug_tuple("Count");
                tuple.field(&count.as_str());
                if let Some(failed) = failed {
                    tuple.field(&failed.as_str());
                }
                if let Some(passed) = passed {
                    tuple.field(&("passed", passed.as_str()));
                }
                if let Some(skipped) = skipped {
                    tuple.field(&("skipped", skipped.as_str()));
                }
                tuple.finish()
            }
        }
    }
}

/// Where a runner's report goes when the check names none.
const OUT_REPORT: &str = "$FEARLEZZ_OUT/junit.xml";

impl Reader {
    /// From `tests = "junit"`, `tests = { junit = "<glob>" }` or
    /// `tests = { count = "<pattern>", failed = "<pattern>", passed = "<pattern>",
    /// skipped = "<pattern>" }`, all but `count` optional.
    pub(crate) fn parse(raw: &toml::Value) -> Result<Reader> {
        let table = raw.as_table();
        let text = |key: &str| table.and_then(|t| t.get(key)).and_then(toml::Value::as_str);
        let regex = |key: &str, pattern: &str| {
            Regex::new(pattern).with_context(|| format!("tests {key} \"{pattern}\""))
        };
        let junit = |glob: &str| Glob::parse(glob, "tests junit").map(Reader::Junit);
        let len = table.map_or(0, toml::Table::len);
        let (failed, passed, skipped) = (text("failed"), text("passed"), text("skipped"));
        let named = [failed, passed, skipped].iter().flatten().count();
        match (raw.as_str(), text("junit"), text("count")) {
            (Some("junit"), ..) => junit(OUT_REPORT),
            (_, Some(glob), None) if len == 1 => junit(glob),
            (_, None, Some(count)) if len == 1 + named => Ok(Reader::Count {
                count: regex("count", count)?,
                failed: failed.map(|f| regex("failed", f)).transpose()?,
                passed: passed.map(|p| regex("passed", p)).transpose()?,
                skipped: skipped.map(|s| regex("skipped", s)).transpose()?,
            }),
            _ => bail!(
                "tests = {raw}: no such reader; use \"junit\", {{ junit = \"<glob>\" }} or \
                 {{ count = \"<pattern>\" }}, with failed = \"<pattern>\" to name the failed tests, \
                 passed = \"<pattern>\" those that passed and skipped = \"<pattern>\" those \
                 skipped"
            ),
        }
    }

    /// How `head` tells less of a test run than this, the base branch's: another way to count, or
    /// the failed tests read another way or not at all, since one it names fails the check
    /// whatever the runner's exit says. Naming the tests that passed only adds names.
    pub(crate) fn weakenings(&self, head: &Reader) -> Vec<Change> {
        let parts = |reader: &Reader| match reader {
            Reader::Junit(glob) => ("junit", glob.written().to_string(), None),
            Reader::Count { count, failed, .. } => (
                "count",
                count.as_str().to_string(),
                failed.as_ref().map(|f| f.as_str().to_string()),
            ),
        };
        let (kind, was, was_failed) = parts(self);
        let (now_kind, now, now_failed) = parts(head);
        let how = "its tests are counted another way";
        let mut found = Vec::new();
        if kind != now_kind {
            found.push(Change::replaced(how, kind, now_kind));
        } else if was != now {
            found.push(Change::replaced(how, was, now));
        }
        match (was_failed, now_failed) {
            // Another reader is named already.
            (Some(was), None) if kind == now_kind => {
                found.push(format!("it no longer reads which tests failed (by {was})").into());
            }
            (Some(was), Some(now)) if was != now => {
                let how = "it reads which tests failed another way";
                found.push(Change::replaced(how, was, now));
            }
            _ => {}
        }
        found
    }

    /// How many tests ran and the cases it names (from JUnit reports each case that ran, from
    /// a `failed` pattern each failed test once, from a `passed` pattern each test that
    /// passed, two of one name twice), and those it skipped. Without a count, why there is none, beside the cases it
    /// still named: a runner that dies before its summary line has named some. A JUnit glob
    /// names reports from the repository root, whatever folder the check runs in.
    pub(crate) fn count(&self, run: &Run<'_>) -> Counted<Result<u64, String>> {
        match self {
            Reader::Count {
                count: re,
                failed,
                passed,
                skipped,
            } => {
                let text: String = match Source::Output.read(run, "output") {
                    Ok(read) => read.into_iter().map(|r| r.text).collect(),
                    Err(why) => return Counted::none(why),
                };
                let mut found = None;
                for caps in re.captures_iter(&text) {
                    let numbers: Vec<u64> = caps
                        .iter()
                        .skip(1)
                        .flatten()
                        .filter_map(|m| m.as_str().parse().ok())
                        .collect();
                    let n = if numbers.is_empty() {
                        1
                    } else {
                        numbers.iter().sum()
                    };
                    *found.get_or_insert(0) += n;
                }
                let mut cases: Vec<Case> = Vec::new();
                let named = failed
                    .as_ref()
                    .map_or_else(Vec::new, |f| failures(&text, f));
                for (i, (at, name)) in named.iter().enumerate() {
                    let Some(name) = name else { continue };
                    if !cases.iter().any(|c| c.name == *name) {
                        let start = text
                            .get(..*at)
                            .and_then(|before| before.rfind('\n'))
                            .map_or(0, |n| n + 1);
                        let next = named.get(i + 1).map(|(at, _)| *at);
                        cases.push(Case {
                            name: (*name).to_string(),
                            file: None,
                            failed: true,
                            flaky: false,
                            output: said(&text, start, next, re),
                        });
                    }
                }
                let names = passed.iter().flat_map(|p| p.captures_iter(&text));
                cases.extend(names.filter_map(|caps| {
                    Some(Case {
                        name: caps.get(1)?.as_str().to_string(),
                        file: None,
                        failed: false,
                        flaky: false,
                        output: None,
                    })
                }));
                let count = found.ok_or_else(|| {
                    format!(
                        "no line of its output matches {}; a runner that prints another summary \
                         needs its own tests reader",
                        re.as_str()
                    )
                });
                let skipped = skipped.iter().flat_map(|s| s.captures_iter(&text));
                let name = |caps: regex::Captures<'_>| Some(caps.get(1)?.as_str().to_string());
                Counted {
                    count,
                    cases,
                    skipped: skipped.filter_map(name).collect(),
                    unread: Vec::new(),
                }
            }
            Reader::Junit(glob) => junit(glob, run),
        }
    }
}

/// The tests the JUnit reports `glob` matches from the repository root name.
fn junit(glob: &Glob, run: &Run<'_>) -> Counted<Result<u64, String>> {
    let at_root = Run {
        folder: None,
        ..*run
    };
    match Source::Glob(glob).read(&at_root, "JUnit report") {
        Ok(read) => {
            let mut skipped = Vec::new();
            let mut unread = Vec::new();
            let mut cases = Vec::new();
            for report in &read {
                let (named, ours, cut) = junit_cases(&report.text, &mut skipped);
                cases.extend(named);
                let broken = report.garbled.filter(|_| ours).map(String::from).or(cut);
                unread.extend(
                    broken.map(|how| format!("the JUnit report {} {how}", run.shown(&report.path))),
                );
            }
            Counted {
                count: Ok(u64::try_from(cases.len()).unwrap_or(u64::MAX)),
                cases,
                skipped,
                unread,
            }
        }
        Err(why) => Counted::none(why),
    }
}

impl Counted<Result<u64, String>> {
    /// Nothing could be read, for this reason.
    fn none(why: String) -> Self {
        Counted {
            count: Err(why),
            cases: Vec::new(),
            skipped: Vec::new(),
            unread: Vec::new(),
        }
    }
}

pub(crate) use fearlezz_proof::Case;

/// The failed tests a `failed` pattern names in `text`, each with where its match starts. A match
/// names one by its first capture; one without it only ends what the test before it printed.
///
/// A group called `listed` is for a line any test can print too: it counts only below a line
/// `failures:` that opens a run's messages, for a name that a list of failures further on holds.
/// Each list answers for what is below the one before it that holds the name, since several test
/// programs may each have a test of that name, and not for a name another match gives there. Of
/// several such lines, the first below the last opening before the list is taken for the runner's
/// own; when a message quoted an opening, and so none is, the last before the list stands in.
///
/// Text alone cannot settle two cases. A message that prints the heading of a test that fails
/// after it hands the rest of itself to that test. And a test that prints the output of another
/// failed run with its list has that run's failures named too, where one of the same name can take
/// the place of a test's own reason.
fn failures<'t>(text: &'t str, pattern: &Regex) -> Vec<(usize, Option<&'t str>)> {
    let mut sure = Vec::new();
    let mut maybe: HashMap<&str, Vec<usize>> = HashMap::new();
    for caps in pattern.captures_iter(text) {
        let Some(at) = caps.get(0).map(|m| m.start()) else {
            continue;
        };
        if let Some(name) = caps.name("listed") {
            maybe.entry(name.as_str()).or_default().push(at);
        } else {
            sure.push((at, caps.get(1).map(|m| m.as_str())));
        }
    }
    let mut given: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, name) in &sure {
        if let Some(name) = name {
            given.entry(name).or_default().push(*at);
        }
    }
    let (opens, lists) = listed(text);
    let mut answered: HashMap<&str, usize> = HashMap::new();
    for (list, name) in lists {
        let since = answered.insert(name, list).unwrap_or(0);
        let mut named = given.get(name).into_iter().flatten();
        if named.any(|at| (since..list).contains(at)) {
            continue;
        }
        let before = opens.iter().take_while(|open| **open < list);
        let (Some(first), Some(last)) = (before.clone().next(), before.last()) else {
            continue;
        };
        let lines = maybe.get(name).into_iter().flatten();
        let mut lines = lines.filter(|at| (since.max(*first)..list).contains(at));
        let own = lines.clone().find(|at| *at > last);
        if let Some(at) = own.or_else(|| lines.next_back()) {
            sure.push((*at, Some(name)));
        }
    }
    sure.sort_unstable();
    // A list can hold a name twice, and a message can quote one.
    sure.dedup();
    sure
}

/// What Rust's test runners say of a run's failures below a line `failures:`: where each such line
/// that opens the messages is, and each name of a list (right below the line, behind four spaces)
/// with where it is.
fn listed(text: &str) -> (Vec<usize>, Vec<(usize, &str)>) {
    let (mut opens, mut names) = (Vec::new(), Vec::new());
    // Where the line `failures:` right above is, and whether a list goes on.
    let (mut at, mut above, mut inside) = (0, None, false);
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\n', '\r']);
        let above_this = above.take();
        inside |= above_this.is_some();
        if let Some(name) = line.strip_prefix("    ").filter(|_| inside) {
            names.push((at, name));
        } else {
            opens.extend(above_this);
            inside = false;
            above = (line == "failures:").then_some(at);
        }
        at += raw.len();
    }
    (opens, names)
}

/// How many lines of what a failed test printed its case keeps.
const SAID: usize = 40;
/// How many characters of each of those lines it keeps.
const SAID_WIDTH: usize = 300;

/// What the failed test whose line a `failed` pattern matched (starting at `at`) printed,
/// cut to [`SAID`] lines of [`SAID_WIDTH`] characters. A matched line the count also matches
/// is the test's result (`--- FAIL: TestA` from `go test -v`), which ends its output: the lines
/// since the result before it. Any other matched line starts it (`---- a stdout ----` from
/// `cargo test`): the lines up to the next failed test's (`next`) or the count's line. None
/// when it printed nothing besides the matched line.
fn said(text: &str, at: usize, next: Option<usize>, count: &Regex) -> Option<String> {
    let rest = text.get(at..)?;
    let matched = rest.lines().next()?;
    let mut lines: Vec<&str> = if count.is_match(matched) {
        let mut before: Vec<&str> = text
            .get(..at)?
            .lines()
            .rev()
            .take_while(|l| !count.is_match(l))
            .collect();
        before.reverse();
        before.push(matched);
        before
    } else {
        let until = next.and_then(|n| n.checked_sub(at)).unwrap_or(usize::MAX);
        let mut from = 0;
        let mut after = Vec::new();
        for (i, raw) in rest.split_inclusive('\n').enumerate() {
            let line = raw.trim_end_matches(['\n', '\r']);
            if from >= until || (i > 0 && count.is_match(line)) {
                break;
            }
            from += raw.len();
            after.push(line);
        }
        after
    };
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines.remove(0);
    }
    if lines.len() < 2 {
        return None;
    }
    let width = |line: &str| match line.char_indices().nth(SAID_WIDTH) {
        Some((cut, _)) => format!("{}...", line.get(..cut).unwrap_or(line)),
        None => line.to_string(),
    };
    let more = lines.len().saturating_sub(SAID);
    Some(if count.is_match(matched) {
        let kept: Vec<String> = lines.iter().skip(more).map(|l| width(l)).collect();
        match more {
            0 => kept.join("\n"),
            more => format!("({more} earlier lines)\n{}", kept.join("\n")),
        }
    } else {
        let kept: Vec<String> = lines.iter().take(SAID).map(|l| width(l)).collect();
        match more {
            0 => kept.join("\n"),
            more => format!("{}\n({more} more lines)", kept.join("\n")),
        }
    })
}

/// Whether `case` comes from the test file `path`: the report names that file, or its class
/// is the file, the file's module (`tests.test_a`), or ends in the file's stem
/// (`crate::red_green`, `com.x.FooTest`). Runners that name neither, such as Go's, name no
/// case.
pub(crate) fn is_from(case: &Case, path: &str) -> bool {
    if case.file.as_deref() == Some(path) {
        return true;
    }
    let class = case.name.rsplit_once("::").map_or("", |(class, _)| class);
    if class.is_empty() {
        return false;
    }
    let bare = path.rsplit_once('.').map_or(path, |(stem, _)| stem);
    let module = bare.replace('/', ".");
    let stem = bare.rsplit('/').next().unwrap_or(bare);
    let last = class.rsplit(['.', ':', '/', '$']).next().unwrap_or(class);
    class == path || class == module || class.starts_with(&format!("{module}.")) || last == stem
}

/// The value of the attribute `name` of an XML element, unescaped.
pub(crate) fn attr(tag: &BytesStart<'_>, name: &str) -> Option<String> {
    let a = tag.try_get_attribute(name).ok()??;
    Some(
        match a.normalized_value(quick_xml::XmlVersion::Implicit1_0) {
            Ok(v) => v.into_owned(),
            // An entity XML does not define (such as `&nbsp;`) is left as written.
            Err(_) => a.value.into_owned(),
        },
    )
}

/// The elements of a JUnit report that say which tests ran and how they went.
const ELEMENTS: [&str; 8] = [
    "testsuites",
    "testsuite",
    "testcase",
    "skipped",
    "failure",
    "error",
    "flakyFailure",
    "flakyError",
];

/// How sure it is that a report says something of a test case.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Said {
    #[default]
    No,
    /// It stands inside another element of the case, so the test may only have printed it.
    Perhaps,
    Surely,
}

/// Whether a report says a test case was skipped.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Skip {
    #[default]
    No,
    Skipped,
    /// It may fail, in the words of a runner that writes how it failed beside that and ends well.
    MayFail,
}

impl Skip {
    /// What the `<skipped>` of a test says: still to do as Node's runner writes it, or tagged
    /// `[!mayfail]` or `[!shouldfail]` as Catch2 does.
    fn of(tag: &BytesStart<'_>) -> Self {
        let says = |name, words| attr(tag, name).is_some_and(|said| said == words);
        if says("type", "todo") || says("message", "TEST_CASE tagged with !mayfail") {
            Self::MayFail
        } else {
            Self::Skipped
        }
    }
}

/// What a report says of a test case.
#[derive(Default)]
struct Says {
    skip: Skip,
    flaky: Said,
    failed: bool,
    /// A test case it printed says failed or flaky.
    printed_failed: bool,
    /// A failure stands outside every test case, after this one.
    failed_after: bool,
    /// Where a comment or CDATA starts that took the end of the element it stands in and a failure
    /// after that, while that element is open. In a report that nests it still ends, and then the
    /// comment or CDATA holds only what the test printed.
    hides: Option<usize>,
}

impl Says {
    /// The case as the report leaves it, an error when it was skipped. A test that failed was not
    /// skipped, unless it may fail, and where the tags do not nest nothing excuses a failure:
    /// whose the words are is not sure then.
    fn judge(&self, mut case: Case, nests: bool) -> Result<Case, Case> {
        let failed = self.failed || self.printed_failed || self.failed_after && !nests;
        // nextest, by default, writes a `<failure>` beside the flaky attempts as well
        // (and exits non zero, which fails the check on its own).
        case.flaky = match self.flaky {
            Said::No => false,
            Said::Surely if nests => !self.printed_failed,
            Said::Perhaps | Said::Surely => !failed,
        };
        case.failed = failed && !case.flaky;
        let skipped = match self.skip {
            Skip::No => false,
            Skip::MayFail if nests && !self.printed_failed => true,
            Skip::Skipped | Skip::MayFail => !failed,
        };
        if skipped { Err(case) } else { Ok(case) }
    }
}

/// The test case a report is in, from its start to its end.
#[derive(Default)]
struct Open {
    case: Option<Case>,
    says: Says,
    /// The element of the case that is open, by its name, and how many of that name are.
    inside: Option<(String, usize)>,
    /// How many test cases it printed are open.
    printed: usize,
    /// A mistake took its closing tag, so the next test case is one beside it.
    ended: bool,
}

impl Open {
    /// Adds the case to `closed`. Gives its place when it ended inside an element of its own: a
    /// closing tag the test printed may have ended it.
    fn close(self, closed: &mut Vec<(Case, Says)>) -> Option<usize> {
        let at = closed.len();
        closed.push((self.case?, self.says));
        self.inside.is_some().then_some(at)
    }

    /// Whether a test case that starts here is one the test printed.
    fn prints(&self) -> bool {
        self.case.is_some() && !self.ended
    }

    /// How sure it is that what stands here is the report's own word on the case.
    fn sure(&self) -> Said {
        match (self.printed, &self.inside) {
            (0, None) => Said::Surely,
            (0, Some(_)) => Said::Perhaps,
            _ => Said::No,
        }
    }

    /// The element `name`, no test case, starts.
    fn enter(&mut self, name: &str) {
        match &mut self.inside {
            Some((inside, deep)) if inside == name => *deep += 1,
            None if self.printed == 0 => self.inside = Some((name.to_owned(), 1)),
            _ => {}
        }
    }

    /// The element `name`, no test case, ends. What the test printed in it ends there too.
    fn leave(&mut self, name: &str) {
        if let Some((inside, deep)) = &mut self.inside
            && inside == name
        {
            *deep -= 1;
            if *deep == 0 {
                self.inside = None;
                self.printed = 0;
                self.says.hides = None;
            }
        }
    }

    /// A comment or CDATA, `text`, starts at `at`.
    fn hide(&mut self, text: &str, at: usize) {
        if let Some((inside, _)) = &self.inside
            && ends_then_fails(text, inside)
        {
            self.says.hides.get_or_insert(at);
        }
    }
}

/// How a report hides a failure, `text` being what stands from the comment or CDATA on.
fn hidden(text: &str) -> String {
    let start: String = text.chars().take(40).collect();
    let start = start.escape_debug();
    format!("hides a failure behind `{start}`, which a test printed unescaped")
}

/// Whether the tags in `text` end an element `name` that started before it, and a failure starts
/// after that.
fn ends_then_fails(text: &str, name: &str) -> bool {
    let mut open = 0_usize;
    let mut tags = text.split('<').skip(1).map(|tag| {
        let (ends, tag) = tag
            .strip_prefix('/')
            .map_or((false, tag), |tag| (true, tag));
        let empty = tag.split('>').next().is_some_and(|t| t.ends_with('/'));
        let word = tag.split(|c: char| c.is_whitespace() || c == '/' || c == '>');
        (ends, empty, word.take(1).collect::<String>())
    });
    let ended = tags.any(|(ends, empty, word)| {
        if word != name || empty {
            return false;
        }
        if ends && open == 0 {
            return true;
        }
        open = if ends { open - 1 } else { open + 1 };
        false
    });
    ended && tags.any(|(ends, _, word)| !ends && matches!(word.as_str(), "failure" | "error"))
}

/// Whether the tags of a report nest, as those of every whole one do. With what a test prints
/// unescaped, or a closing tag a mistake took, they may not, and then a closing tag no longer says
/// what it ends.
#[derive(Default)]
struct Nesting {
    open: Vec<String>,
    broken: bool,
}

impl Nesting {
    fn read(&mut self, event: Option<&Event<'_>>) {
        match event {
            _ if self.broken => {}
            Some(Event::Start(tag)) => self.open.push(tag.name().as_ref().to_owned()),
            Some(Event::End(tag)) => {
                self.broken = self.open.pop().as_deref() != Some(tag.name().as_ref());
            }
            None => self.broken = !self.open.is_empty(),
            Some(_) => {}
        }
    }
}

/// The test cases of one report that were not skipped, the names of the others going to
/// `skips`: those with a `<failure>` or `<error>` inside failed, and those with a
/// `<flakyFailure>` or `<flakyError>` (Surefire's word for a failed attempt before a pass, which
/// Playwright and nextest write too) passed only on a rerun. A `<rerunFailure>` comes after a
/// `<failure>`, so a test that failed its reruns too is a failure. A report cut short (a runner that
/// crashed) gives the cases up to the cut. Also whether it is a JUnit report at all, and how it
/// breaks off or hides a failure.
///
/// A test case inside another is one the test printed without escaping it: it is no test, and a
/// whole one does not end the test. A failure in it may be the test's own, so it fails the test. A
/// failure outside every test case is the suite's own and says nothing of a test, but where the tags
/// do not nest it is taken for the last test's, or for that of the last one surely cut short.
fn junit_cases(text: &str, skips: &mut Vec<String>) -> (Vec<Case>, bool, Option<String>) {
    let mut xml = Xml::new(text, &ELEMENTS);
    let mut closed = Vec::new();
    let mut open = Open::default();
    let mut nesting = Nesting::default();
    // The last case that ended inside an element of its own, which no whole report has.
    let mut cut: Option<usize> = None;
    // Other tools' reports have an `<error>` too.
    let mut ours = false;
    loop {
        let from = xml.at();
        let event = xml.next();
        nesting.read(event.as_ref());
        let read = text.get(from..xml.at()).unwrap_or_default();
        // Comments and CDATA may hold any text.
        if matches!(event, Some(Event::Comment(_) | Event::CData(_))) {
            open.hide(read, from);
        } else {
            // Closing tags that what was read as something else took with it, all but the event's own.
            let own = matches!(&event, Some(Event::End(tag)) if tag.name().as_ref() == "testcase");
            for _ in read.matches("</testcase").skip(usize::from(own)) {
                nesting.broken = true;
                match open.printed.checked_sub(1) {
                    Some(printed) => open.printed = printed,
                    None => open.ended = true,
                }
            }
        }
        let (tag, empty) = match event {
            Some(Event::Start(tag)) => (tag, false),
            Some(Event::Empty(tag)) => (tag, true),
            Some(Event::End(tag)) if tag.local_name().as_ref() != "testcase" => {
                open.leave(tag.local_name().as_ref());
                continue;
            }
            Some(Event::End(_)) if open.printed > 0 => {
                open.printed -= 1;
                continue;
            }
            Some(Event::End(_)) => {
                cut = std::mem::take(&mut open).close(&mut closed).or(cut);
                continue;
            }
            None => {
                open.close(&mut closed);
                break;
            }
            Some(_) => continue,
        };
        ours |= matches!(
            tag.local_name().as_ref(),
            "testsuites" | "testsuite" | "testcase"
        );
        match tag.local_name().as_ref() {
            "testcase" if open.prints() => open.printed += usize::from(!empty),
            "testcase" => {
                let name = attr(&tag, "name").unwrap_or_default();
                let name = match attr(&tag, "classname").filter(|c| !c.is_empty()) {
                    Some(class) => format!("{class}::{name}"),
                    None => name,
                };
                let case = Case {
                    name,
                    file: attr(&tag, "file"),
                    failed: false,
                    flaky: false,
                    output: None,
                };
                if empty {
                    closed.push((case, Says::default()));
                } else {
                    // One still open lost its closing tag to a mistake.
                    cut = std::mem::take(&mut open).close(&mut closed).or(cut);
                    open.case = Some(case);
                }
                continue;
            }
            "skipped" => {
                let skip = match open.sure() {
                    Said::Surely => Skip::of(&tag),
                    Said::Perhaps => Skip::Skipped,
                    Said::No => Skip::No,
                };
                open.says.skip = open.says.skip.max(skip);
            }
            "failure" | "error" | "flakyFailure" | "flakyError" if open.printed > 0 => {
                open.says.printed_failed = true;
            }
            "flakyFailure" | "flakyError" => open.says.flaky = open.says.flaky.max(open.sure()),
            "failure" | "error" if open.case.is_some() => open.says.failed = true,
            "failure" | "error" => {
                let at = cut.or(closed.len().checked_sub(1));
                if let Some((_, says)) = at.and_then(|at| closed.get_mut(at)) {
                    says.failed_after = true;
                }
            }
            _ => {}
        }
        if !empty && open.case.is_some() && tag.local_name().as_ref() != "testcase" {
            open.enter(tag.local_name().as_ref());
        }
    }
    let hides = closed.iter().find_map(|(_, says)| says.hides);
    let mut cases = Vec::new();
    for (case, says) in closed {
        match says.judge(case, !nesting.broken) {
            Ok(case) => cases.push(case),
            Err(skipped) => skips.push(skipped.name),
        }
    }
    let hides = hides.and_then(|at| text.get(at..)).map(hidden);
    (cases, ours, xml.breaks_off().or(hides))
}

#[cfg(test)]
mod tests {
    use super::{Reader, is_from};

    #[test]
    fn a_reader_as_part_of_a_key_is_what_was_written() {
        let junit = Reader::parse(&toml::Value::String("junit".into())).unwrap();
        assert_eq!(format!("{junit:?}"), r#"Junit("$FEARLEZZ_OUT/junit.xml")"#);
    }

    #[test]
    fn a_pattern_sums_the_numbers_it_captures() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join(crate::read::LOG);
        std::fs::write(
            &log,
            "test result: FAILED. 3 passed; 2 failed\ntest result: ok. 4 passed; 0 failed\n",
        )
        .unwrap();
        let raw: toml::Value = toml::from_str(r"count = '(\d+) passed; (\d+) failed'").unwrap();
        let reader = Reader::parse(&raw).unwrap();
        let run = crate::read::Run {
            out: dir.path(),
            root: dir.path(),
            folder: None,
            since: std::time::SystemTime::UNIX_EPOCH,
        };
        let read = reader.count(&run);
        assert_eq!((read.count, read.cases), (Ok(9), Vec::new()));
    }

    #[test]
    fn a_pattern_reads_output_that_is_not_utf8() {
        let dir = tempfile::tempdir().unwrap();
        let mut log = b"caf\xe9\n".to_vec();
        log.extend_from_slice(b"test result: ok. 2 passed; 0 failed\n");
        std::fs::write(dir.path().join(crate::read::LOG), log).unwrap();
        let raw: toml::Value = toml::from_str(r"count = '(\d+) passed; (\d+) failed'").unwrap();
        let run = crate::read::Run {
            out: dir.path(),
            root: dir.path(),
            folder: None,
            since: std::time::SystemTime::UNIX_EPOCH,
        };
        let read = Reader::parse(&raw).unwrap().count(&run);
        assert_eq!((read.count, read.cases), (Ok(2), Vec::new()));
    }

    #[test]
    fn a_careless_junit_report_is_read_past_its_mistake() {
        let report = r#"<testsuite><testcase name="a"><system-out>a < b</system-out></testcase>
<testcase name="b"><failure/></testcase></testsuite>"#;
        let cases = super::junit_cases(report, &mut Vec::new()).0;
        let names: Vec<(&str, bool)> = cases.iter().map(|c| (c.name.as_str(), c.failed)).collect();
        assert_eq!(names, [("a", false), ("b", true)]);
    }

    #[test]
    fn a_junit_report_names_its_cases_and_which_failed() {
        let report = r#"<testsuites><testsuite name="s">
<testcase classname="tests.test_a" name="adds &amp; keeps" time="0.1"/>
<testcase name="bare" classname=""><failure message="a > b">boom</failure></testcase>
<testcase classname="a.test.ts" name="errs" file="src/a.test.ts"><error/></testcase>
<testcase classname="x" name="skip"><skipped/></testcase>
</testsuite></testsuites>"#;
        let cases = super::junit_cases(report, &mut Vec::new()).0;
        let names: Vec<(&str, bool)> = cases.iter().map(|c| (c.name.as_str(), c.failed)).collect();
        assert_eq!(
            names,
            [
                ("tests.test_a::adds & keeps", false),
                ("bare", true),
                ("a.test.ts::errs", true)
            ]
        );
        assert!(is_from(&cases[0], "tests/test_a.py"));
        assert!(is_from(&cases[2], "src/a.test.ts"));
        assert!(!is_from(&cases[0], "tests/test_b.py"));
    }
}
