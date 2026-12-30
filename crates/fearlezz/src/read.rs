//! Reading what a tool wrote: where a reader finds it (the check's stdout, all it printed, a
//! file in `$FEARLEZZ_OUT` or a glob of reports) and how a path a tool names becomes a
//! repository path. Findings, test counts, coverage, pictures and texts all read through
//! here, so where output comes from is decided once.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context as _, Result};
use globset::{GlobBuilder, GlobMatcher};
use quick_xml::Error;
use quick_xml::events::{BytesStart, Event};

/// What a glob starts with to name files in the run's own folder.
const OUT: &str = "$FEARLEZZ_OUT/";

/// The file in a run's folder its stdout goes to when a reader reads it apart from the log.
pub(crate) const STDOUT: &str = "stdout.txt";

/// The file in a run's folder that holds everything it printed but a stdout kept apart.
pub(crate) const LOG: &str = "output.log";

/// Which reading of test and coverage reports, of cargo's builds and of joined commands judged a
/// run, counted up when one that passed before fails: 1 fails a report that breaks off or that
/// nobody can read, 2 a JUnit report with a failure that a skip or tags a test printed hid, 3 one
/// with a failure that a comment or CDATA a test printed hid, 4 a cargo build whose failed build
/// script an old lint hid, 5 joined commands before an `|| exit 1` whose last one an old finding
/// hid, 6 a SARIF result that blocks and names no file, which was taken for one on a line the change
/// did not touch. Stored with each result, never part of its key, by which verdicts on pictures hold.
pub(crate) const READERS: u32 = 6;

/// The first of [`READERS`] that reads a JUnit report as this one does.
pub(crate) const JUNIT_READER: u32 = 3;

/// The first of [`READERS`] that reads a coverage report as this one does.
pub(crate) const COVERAGE_READER: u32 = 1;

/// The first of [`READERS`] that reads a cargo build that failed as this one does.
pub(crate) const CARGO_READER: u32 = 4;

/// The first of [`READERS`] that finds the last of joined commands before an `|| exit 1`.
pub(crate) const JOINED_READER: u32 = 5;

/// The first of [`READERS`] that places a SARIF result as this one does.
pub(crate) const SARIF_READER: u32 = 6;

/// Where a run left what its tools wrote.
#[derive(Clone, Copy)]
pub(crate) struct Run<'a> {
    /// Its `$FEARLEZZ_OUT`, which holds its log and kept apart stdout too.
    pub out: &'a Path,
    /// The checkout.
    pub root: &'a Path,
    /// The folder the check ran in, if not the root.
    pub folder: Option<&'a str>,
    /// When it started: a report from before is another run's, never proof of this one.
    pub since: SystemTime,
}

/// Where a reader finds what a tool wrote.
#[derive(Clone, Copy)]
pub(crate) enum Source<'a> {
    /// The check's stdout, kept apart from its log.
    Stdout,
    /// Everything the check printed: its log and a stdout kept apart.
    Output,
    /// A file the tool wrote in `$FEARLEZZ_OUT`; with `else_stdout`, the stdout (kept apart
    /// from the log) when it wrote none there.
    Out {
        file: &'static str,
        else_stdout: bool,
    },
    /// Every report matching a glob that this run wrote.
    Glob(&'a Glob),
}

/// One text a tool wrote, and the file it is in.
pub(crate) struct Report {
    pub path: PathBuf,
    pub text: String,
    /// Why the text of a report a glob matched is only a guess. A glob may match binary files
    /// beside the reports, so it is for the reader of a format to say this of its own.
    pub garbled: Option<&'static str>,
}

impl Report {
    /// The report a glob matched at `path`, which has to open and be in UTF-8 to be proof; none
    /// when it is from before `since`.
    fn matched(path: PathBuf, since: SystemTime) -> std::io::Result<Option<Report>> {
        if std::fs::metadata(&path)?.modified()? < since {
            return Ok(None);
        }
        let bytes = std::fs::read(&path)?;
        let (text, garbled) = match std::str::from_utf8(&bytes) {
            Ok(text) => (unmarked(text), None),
            Err(_) => (guess(&bytes), Some("is not UTF-8")),
        };
        Ok(Some(Report {
            path,
            text,
            garbled,
        }))
    }
}

/// What bytes that are not UTF-8 seem to say: UTF-16 when they begin with its mark, as
/// PowerShell writes it, else with each byte that does not fit replaced.
fn guess(bytes: &[u8]) -> String {
    let wide = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let (pairs, _) = rest.as_chunks::<2>();
        String::from_utf16_lossy(&pairs.iter().copied().map(unit).collect::<Vec<u16>>())
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => unmarked(&String::from_utf8_lossy(bytes)),
    }
}

/// A text without the mark tools on Windows begin a file with.
fn unmarked(text: &str) -> String {
    text.strip_prefix('\u{feff}').unwrap_or(text).to_string()
}

impl Source<'_> {
    /// Whether a run keeps the check's stdout apart from its log, for this source to read it.
    pub(crate) fn reads_stdout(self) -> bool {
        matches!(
            self,
            Source::Stdout
                | Source::Out {
                    else_stdout: true,
                    ..
                }
        )
    }

    /// What the tool wrote there: one text for a stream or a file (empty when it wrote none),
    /// or each report a glob matches. A file that is there but cannot be read is an error, as
    /// is a glob that matches no report this run wrote, saying `what` it looked for.
    pub(crate) fn read(self, run: &Run<'_>, what: &str) -> Result<Vec<Report>, String> {
        let report = |path: PathBuf| {
            let text = text(&path)?;
            Ok::<_, String>(Report {
                path,
                text,
                garbled: None,
            })
        };
        let stdout = run.out.join(STDOUT);
        Ok(match self {
            Source::Stdout => vec![report(stdout)?],
            Source::Output => {
                let mut log = report(run.out.join(LOG))?;
                log.text.push_str(&report(stdout)?.text);
                vec![log]
            }
            Source::Out { file, else_stdout } => {
                let file = run.out.join(file);
                vec![report(if else_stdout && !file.exists() {
                    stdout
                } else {
                    file
                })?]
            }
            Source::Glob(glob) => return glob.reports(run, what),
        })
    }
}

/// The text of a file a run may have left, empty when it left none. A byte that is not UTF-8
/// (Latin-1 output, binary data) never empties it, and the mark tools on Windows begin a file
/// with is no part of it. The error names the file.
pub(crate) fn text(path: &Path) -> Result<String, String> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => {
            let name = path.file_name().unwrap_or(path.as_os_str());
            return Err(format!("{}: {e}", name.to_string_lossy()));
        }
    };
    Ok(unmarked(&String::from_utf8_lossy(&bytes)))
}

/// A glob a check names files by, as written: from `$FEARLEZZ_OUT` when it starts so.
#[derive(Clone)]
pub(crate) struct Glob {
    written: String,
    matcher: GlobMatcher,
}

/// Only what was written, since this is part of a check's key: the compiled matcher's form
/// changes with the glob library.
impl std::fmt::Debug for Glob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.written.fmt(f)
    }
}

impl Glob {
    /// From the glob as written in the check's key `what`.
    pub(crate) fn parse(written: &str, what: &str) -> Result<Glob> {
        let matcher = GlobBuilder::new(Glob::pattern_of(written))
            .literal_separator(true)
            .build()
            .with_context(|| format!("{what} \"{written}\""))?
            .compile_matcher();
        Ok(Glob {
            written: written.to_string(),
            matcher,
        })
    }

    fn pattern_of(written: &str) -> &str {
        written.strip_prefix(OUT).unwrap_or(written)
    }

    /// The glob as written.
    pub(crate) fn written(&self) -> &str {
        &self.written
    }

    /// Every file below `base` it matches, as a sorted path from there. `whole` walks every
    /// folder; otherwise hidden folders and installed packages are skipped, as no report is
    /// there.
    /// A linked folder is not followed then either (a `result` link into the nix store).
    pub(crate) fn matches(&self, base: &Path, whole: bool) -> Vec<String> {
        let skip = |e: &std::fs::DirEntry| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            !whole
                && (name.starts_with('.')
                    || name == "node_modules"
                    || e.file_type().is_ok_and(|t| t.is_symlink()))
        };
        let mut found: Vec<String> = crate::files::walk_skipping(base, base, skip)
            .into_iter()
            .filter(|rel| self.matcher.is_match(rel))
            .collect();
        found.sort();
        found
    }

    /// A match's path below the glob's fixed folders (those before the first segment with a
    /// wildcard), without its extension: `stills/desktop/home.png` matched by
    /// `stills/**/*.png` is `desktop/home`.
    pub(crate) fn id<'r>(&self, rel: &'r str) -> &'r str {
        let pattern = Glob::pattern_of(&self.written);
        // The file name segment is never a folder, so only the ones before it count.
        let folders = pattern.rsplit_once('/').map_or("", |(dirs, _)| dirs);
        let fixed: String = folders
            .split('/')
            .filter(|s| !s.is_empty())
            .take_while(|s| !s.contains(['*', '?', '[', '{']))
            .flat_map(|s| [s, "/"])
            .collect();
        let below = rel.strip_prefix(fixed.as_str()).unwrap_or(rel);
        below.rsplit_once('.').map_or(below, |(stem, _)| stem)
    }

    /// Every report it matches that `run` wrote: in `$FEARLEZZ_OUT` for a glob that starts
    /// there, otherwise from the check's folder (or the root), changed since the run began.
    /// None is an error saying `what` it looked for, as is one that cannot be opened.
    fn reports(&self, run: &Run<'_>, what: &str) -> Result<Vec<Report>, String> {
        let folder = run.folder.map(|f| run.root.join(f));
        let base = if self.written.starts_with(OUT) {
            run.out
        } else {
            folder.as_deref().unwrap_or(run.root)
        };
        let mut reports = Vec::new();
        for rel in self.matches(base, false) {
            let path = base.join(rel);
            let shown = run.shown(&path);
            let report = Report::matched(path, run.since)
                .map_err(|e| format!("the {what} {shown} cannot be opened: {e}"))?;
            reports.extend(report);
        }
        if reports.is_empty() {
            return Err(format!(
                "no {what} matching {} written by this run; the runner wrote none, or wrote it \
                 elsewhere",
                self.written
            ));
        }
        Ok(reports)
    }
}

/// An XML report, read one event at a time. A careless reporter (an unescaped `<` in its
/// output) is read past where that loses none of the report's own elements.
pub(crate) struct Xml<'t> {
    text: &'t str,
    /// The elements that say something, the outermost ones included.
    elements: &'t [&'t str],
    reader: quick_xml::Reader<&'t [u8]>,
    /// The outermost element, how many of its name are open now, and at most were.
    outer: Option<String>,
    open: usize,
    deepest: usize,
    /// Whether it held any of `elements`, so it is a report and not another kind of file.
    pub seen: bool,
    /// Where a mistake starts that took some of `elements` with it, the first one.
    lost: Option<usize>,
}

impl<'t> Xml<'t> {
    pub(crate) fn new(text: &'t str, elements: &'t [&'t str]) -> Self {
        let mut reader = quick_xml::Reader::from_str(text);
        reader.config_mut().check_end_names = false;
        reader.config_mut().allow_unmatched_ends = true;
        Xml {
            text,
            elements,
            reader,
            outer: None,
            open: 0,
            deepest: 0,
            seen: false,
            lost: None,
        }
    }

    /// The next event, none at the end or where nothing more can be read.
    pub(crate) fn next(&mut self) -> Option<Event<'t>> {
        loop {
            let at = self.at();
            let event = match self.reader.read_event() {
                Ok(Event::Eof) => return None,
                Ok(event) => event,
                Err(why) => {
                    // The reader ends at any other mistake, wherever it stands.
                    let on = matches!(why, Error::IllFormed(_)) && self.at() > at;
                    let until = if on { self.at() } else { self.text.len() };
                    if self.tags(at, until).any(|tag| self.names(tag)) {
                        self.lost.get_or_insert(at);
                    }
                    if on {
                        continue;
                    }
                    return None;
                }
            };
            // Comments and CDATA may hold any text.
            let any = matches!(event, Event::Comment(_) | Event::CData(_));
            if !any && self.swallows(at) {
                self.lost.get_or_insert(at);
            }
            match &event {
                Event::Start(tag) | Event::Empty(tag) => {
                    let full = tag.name();
                    let name = full.as_ref();
                    self.seen |= self.elements.contains(&tag.local_name().as_ref());
                    if self.open == 0 {
                        self.outer = Some(name.to_string());
                    }
                    if matches!(event, Event::Start(_)) && self.outer.as_deref() == Some(name) {
                        self.open += 1;
                        self.deepest = self.deepest.max(self.open);
                    }
                }
                Event::End(tag) if self.outer.as_deref() == Some(tag.name().as_ref()) => {
                    self.open = self.open.saturating_sub(1);
                }
                _ => {}
            }
            return Some(event);
        }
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

    /// Where in the text the next event starts.
    pub(crate) fn at(&self) -> usize {
        usize::try_from(self.reader.buffer_position()).unwrap_or(usize::MAX)
    }

    /// What follows each `<` of the text between two places, the first one's own included.
    fn tags(&self, from: usize, until: usize) -> impl Iterator<Item = &'t str> {
        let part = self.text.get(from..until).unwrap_or_default();
        part.trim_start_matches('<').split('<')
    }

    /// Whether what follows a `<` starts one of `elements`.
    fn names(&self, tag: &str) -> bool {
        let name = tag.split(|c: char| c.is_whitespace() || c == '/' || c == '>');
        name.take(1).any(|name| self.elements.contains(&name))
    }

    /// Whether what was read from `at` as one tag ran on over one of `elements`. A quote too many
    /// or an unescaped `<` takes all up to a quote further down, and a `List<? extends A>` all up
    /// to the `?>` of a `Class<?>`. XML allows no `<` in a tag, so what is there is lost, also
    /// where the quotes happen to match.
    fn swallows(&self, at: usize) -> bool {
        let mut inside = self.tags(at, self.at()).skip(1);
        inside.any(|tag| self.names(tag))
    }

    /// Once read to its end: how the text stops before the report does, or where it cannot be
    /// read, if so. Another kind of file, whatever tags it holds, does neither.
    pub(crate) fn breaks_off(&self) -> Option<String> {
        let rest = self.text.trim_start().strip_prefix('<')?;
        let Some(outer) = &self.outer else {
            let name = rest.split(char::is_whitespace).next().unwrap_or(rest);
            let starts = |e: &&str| !name.is_empty() && e.starts_with(name);
            let report = rest.starts_with("?xml") || self.elements.iter().any(starts);
            return report.then(|| "breaks off before its first element".into());
        };
        if !self.seen {
            return None;
        }
        // An unescaped `<` right before the closing tag can swallow it.
        let close = format!("</{outer}>");
        let swallowed = self.deepest == 1 && self.text.trim_end().ends_with(&close);
        if self.open > 0 && !swallowed {
            return Some(format!("breaks off before its closing `{close}`"));
        }
        let from = self.text.get(self.lost?..)?;
        let start: String = from.chars().take(40).collect();
        Some(format!("cannot be read past `{}`", start.escape_debug()))
    }
}

/// Where a path a tool names is.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// A file of the checkout, by its path from the root.
    Repo(String),
    /// An absolute path outside the checkout (a dependency, the toolchain).
    Outside(String),
    /// A path from the checkout that names no file there: written from another folder.
    Lost(String),
}

impl Run<'_> {
    /// A report's path as a person finds it: from `$FEARLEZZ_OUT`, or from the root.
    pub(crate) fn shown(&self, report: &Path) -> String {
        let below = report.strip_prefix(self.out);
        let below = below.or_else(|_| report.strip_prefix(self.root));
        below.unwrap_or(report).to_string_lossy().into_owned()
    }

    /// Where a path a tool names is: a `file://` URI or absolute path inside the checkout,
    /// or a relative path from the check's folder first (the root may hold a file of the same
    /// name), then from the root.
    pub(crate) fn place(&self, file: &str) -> Place {
        let decoded;
        let file = match file.trim().strip_prefix("file://") {
            Some(uri) => {
                decoded = percent_decode(uri);
                decoded.as_str()
            }
            None => file.trim(),
        };
        let path = Path::new(file);
        if path.is_absolute() {
            return match path.strip_prefix(self.root) {
                Ok(rel) => {
                    let rel = rel.to_string_lossy().to_string();
                    if self.root.join(&rel).is_file() {
                        Place::Repo(rel)
                    } else {
                        Place::Lost(rel)
                    }
                }
                Err(_) => Place::Outside(file.to_string()),
            };
        }
        let file = file.trim_start_matches("./");
        self.folder
            .map(|f| format!("{f}/{file}"))
            .into_iter()
            .chain([file.to_string()])
            .find(|p| self.root.join(p).is_file())
            .map_or_else(|| Place::Lost(file.to_string()), Place::Repo)
    }
}

/// A URI path with `%XX` escapes (such as `%20` for a space) decoded.
fn percent_decode(uri: &str) -> String {
    let bytes = uri.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        if let (b'%', Some(v)) = (b, hex) {
            out.push(v);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run<'a>(root: &'a Path, folder: Option<&'a str>) -> Run<'a> {
        Run {
            out: root,
            root,
            folder,
            since: SystemTime::UNIX_EPOCH,
        }
    }

    #[test]
    fn paths_are_placed_from_the_folder_then_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("app/src")).unwrap();
        std::fs::create_dir_all(root.join("my dir")).unwrap();
        for file in ["app/src/a.rs", "src.rs", "app/src.rs", "my dir/a.rs"] {
            std::fs::write(root.join(file), "").unwrap();
        }
        let at = run(root, Some("app"));
        let repo = |p: &str| Place::Repo(p.into());
        assert_eq!(at.place("src.rs"), repo("app/src.rs"));
        assert_eq!(at.place("./src/a.rs"), repo("app/src/a.rs"));
        assert_eq!(run(root, None).place("src.rs"), repo("src.rs"));
        let uri = format!("file://{}/my%20dir/a.rs", root.display());
        assert_eq!(at.place(&uri), repo("my dir/a.rs"));
        assert_eq!(
            at.place("/rustc/x.rs"),
            Place::Outside("/rustc/x.rs".into())
        );
        assert_eq!(at.place("gone.rs"), Place::Lost("gone.rs".into()));
        let missing = format!("{}/gone.rs", root.display());
        assert_eq!(at.place(&missing), Place::Lost("gone.rs".into()));
    }

    #[test]
    fn a_match_is_named_below_the_fixed_folders() {
        let glob = Glob::parse("$FEARLEZZ_OUT/stills/**/*.png", "stills").unwrap();
        assert_eq!(glob.id("stills/desktop/home.png"), "desktop/home");
        assert_eq!(glob.written(), "$FEARLEZZ_OUT/stills/**/*.png");
        let flat = Glob::parse("*.txt", "texts").unwrap();
        assert_eq!(flat.id("plan.txt"), "plan");
    }

    #[test]
    fn a_bad_glob_names_the_key_and_the_glob() {
        let Err(e) = Glob::parse("[", "tests junit") else {
            panic!("a lone [ is no glob");
        };
        assert!(format!("{e:#}").starts_with("tests junit \"[\": "), "{e:#}");
    }

    /// One that goes between the match and the read may have named a failure.
    #[test]
    fn a_matched_report_that_is_gone_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("junit.xml");
        assert_eq!(text(&path).unwrap(), "");
        let Err(why) = Report::matched(path, SystemTime::UNIX_EPOCH) else {
            panic!("a report that is gone says nothing");
        };
        assert_eq!(why.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn a_glob_reads_only_reports_this_run_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("node_modules/x")).unwrap();
        std::fs::write(root.join("node_modules/x/junit.xml"), "theirs").unwrap();
        std::fs::write(root.join("junit.xml"), "ours").unwrap();
        let glob = Glob::parse("**/junit.xml", "tests junit").unwrap();
        let at = run(root, None);
        let reports = Source::Glob(&glob).read(&at, "JUnit report").unwrap();
        let texts: Vec<&str> = reports.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["ours"]);
        let later = Run {
            since: SystemTime::now() + std::time::Duration::from_secs(60),
            ..at
        };
        let Err(why) = Source::Glob(&glob).read(&later, "JUnit report") else {
            panic!("a report from before the run is not read");
        };
        assert_eq!(
            why,
            "no JUnit report matching **/junit.xml written by this run; the runner wrote none, \
             or wrote it elsewhere"
        );
    }
}
