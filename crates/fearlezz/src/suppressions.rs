//! The comments and attributes a change adds that silence a linter (`#[allow]`,
//! `eslint-disable`, `noqa`), read from the files themselves: a linter never reports what it
//! was told not to say. One that was there on the base commit is not new, wherever it moved,
//! and words in a string or in prose silence nothing, since a warning that is wrong teaches
//! people to skip the right ones.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use anyhow::Result;
use fearlezz_proof::suppressions::{Silences, Suppression};

use crate::config::Config;
use crate::lints::Tool;
use crate::proof::Proof;
use crate::state::Worktree;

/// Folders of data that tests read, and of code that is not the project's own: no linter of the
/// project reads them.
const NOT_LINTED: &[&str] = &[
    "fixtures",
    "__fixtures__",
    "testdata",
    "__snapshots__",
    "vendor",
    "third_party",
    "node_modules",
];

/// What sets a family of languages apart when telling its code from its text.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Rust,
    /// JavaScript and what holds it: templates with code in them, and regular expressions.
    Script,
    /// A page: prose, but for its comments, its scripts and its styles.
    Page,
    /// A page whose markup holds code between braces too.
    Component,
    /// Annotations that name what they silence in strings.
    Jvm,
    /// Shells and YAML, where a `#` starts a comment only after a space.
    Spaced,
    Other,
}

/// How a string is written.
struct Quote {
    mark: &'static str,
    /// A backslash takes the next character's meaning away.
    escapes: bool,
    /// It may run over lines.
    lines: bool,
}

const fn quote(mark: &'static str) -> Quote {
    Quote {
        mark,
        escapes: true,
        lines: false,
    }
}

const fn long(mark: &'static str, escapes: bool) -> Quote {
    Quote {
        mark,
        escapes,
        lines: true,
    }
}

/// How the files of some languages write comments and strings.
struct Syntax {
    files: &'static [&'static str],
    family: Family,
    /// What the rest of a line is a comment after.
    comment: &'static str,
    blocks: &'static [(&'static str, &'static str)],
    /// The longer mark before the one it starts with.
    quotes: &'static [Quote],
}

const C_BLOCK: &[(&str, &str)] = &[("/*", "*/")];

const SYNTAXES: &[Syntax] = &[
    Syntax {
        files: &["rs"],
        family: Family::Rust,
        comment: "//",
        blocks: C_BLOCK,
        quotes: &[long("\"", true)],
    },
    Syntax {
        files: &["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"],
        family: Family::Script,
        comment: "//",
        blocks: C_BLOCK,
        quotes: &[quote("\""), quote("'")],
    },
    Syntax {
        files: &["vue", "html"],
        family: Family::Page,
        comment: "//",
        blocks: C_BLOCK,
        quotes: &[quote("\""), quote("'")],
    },
    Syntax {
        files: &["svelte", "astro"],
        family: Family::Component,
        comment: "//",
        blocks: C_BLOCK,
        quotes: &[quote("\""), quote("'")],
    },
    Syntax {
        files: &["css", "scss", "less"],
        family: Family::Other,
        comment: "//",
        blocks: C_BLOCK,
        quotes: &[quote("\""), quote("'")],
    },
    Syntax {
        files: &["kt", "kts", "java"],
        family: Family::Jvm,
        comment: "//",
        blocks: C_BLOCK,
        quotes: &[long("\"\"\"", false), quote("\""), quote("'")],
    },
    Syntax {
        files: &["go"],
        family: Family::Other,
        comment: "//",
        blocks: C_BLOCK,
        quotes: &[long("`", false), quote("\""), quote("'")],
    },
    Syntax {
        files: &["dart", "swift"],
        family: Family::Other,
        comment: "//",
        blocks: C_BLOCK,
        quotes: &[
            long("\"\"\"", true),
            long("'''", true),
            quote("\""),
            quote("'"),
        ],
    },
    Syntax {
        files: &["py", "pyi", "toml"],
        family: Family::Other,
        comment: "#",
        blocks: &[],
        quotes: &[
            long("\"\"\"", true),
            long("'''", true),
            quote("\""),
            quote("'"),
        ],
    },
    Syntax {
        files: &["sh", "bash", "zsh"],
        family: Family::Spaced,
        comment: "#",
        blocks: &[],
        quotes: &[long("\"", true), long("'", false)],
    },
    Syntax {
        files: &["yml", "yaml"],
        family: Family::Spaced,
        comment: "#",
        blocks: &[],
        quotes: &[quote("\""), quote("'")],
    },
];

fn extension(path: &str) -> &str {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
}

/// The syntax of `path`; None for one no linter's comments are known in, for data of tests and
/// for code that is not the project's own.
fn syntax(path: &str) -> Option<&'static Syntax> {
    let (folders, _) = path.rsplit_once('/').unwrap_or_default();
    if folders.split('/').any(|f| NOT_LINTED.contains(&f)) {
        return None;
    }
    let extension = extension(path);
    SYNTAXES.iter().find(|s| s.files.contains(&extension))
}

/// What the next stretch of a file is, with its length in bytes.
enum Next {
    Code(usize),
    Text(usize),
    Comment(usize),
}

/// What the text read so far leaves open.
#[derive(Default)]
struct Open {
    /// The braces open in each `${` of a template being read, the innermost last.
    templates: Vec<usize>,
    /// What ends the script, the style or the braces of a page being read.
    script: Option<&'static str>,
    /// The braces open inside those braces.
    braces: usize,
    /// What closes strings and is nowhere in the rest, so it is looked for once.
    unclosed: BTreeSet<String>,
}

impl Open {
    /// Whether `close` is known to be nowhere in the rest; else what `find` finds, noted when
    /// that is nothing.
    fn once(&mut self, close: &str, find: impl FnOnce() -> Option<usize>) -> Option<usize> {
        if self.unclosed.contains(close) {
            return None;
        }
        let found = find();
        if found.is_none() {
            self.unclosed.insert(close.into());
        }
        found
    }
}

/// A file with its comments and strings told from its code.
struct Source<'a> {
    text: &'a str,
    /// `text` byte for byte, each comment as spaces and each string as underscores.
    code: String,
    comments: Vec<Range<usize>>,
    /// Where each line starts.
    lines: Vec<usize>,
}

impl Syntax {
    fn read<'a>(&self, text: &'a str) -> Source<'a> {
        let mut source = Source {
            text,
            code: String::with_capacity(text.len()),
            comments: Vec::new(),
            lines: std::iter::once(0)
                .chain(text.match_indices('\n').map(|(at, _)| at + 1))
                .collect(),
        };
        let mut open = Open::default();
        let mut at = 0;
        while let Some(rest) = text.get(at..).filter(|r| !r.is_empty()) {
            let (len, fill) = match self.next(rest, &source.code, &mut open) {
                Next::Code(len) => (len, None),
                Next::Text(len) => (len, Some('_')),
                Next::Comment(len) => {
                    source.comments.push(at..at + len);
                    (len, Some(' '))
                }
            };
            let part = rest.get(..len).unwrap_or(rest);
            match fill {
                None => source.code.push_str(part),
                Some(fill) => {
                    for c in part.chars() {
                        if c == '\n' {
                            source.code.push(c);
                        } else {
                            source.code.extend(std::iter::repeat_n(fill, c.len_utf8()));
                        }
                    }
                }
            }
            at += part.len();
        }
        source
    }

    fn is_script(&self) -> bool {
        matches!(
            self.family,
            Family::Script | Family::Page | Family::Component
        )
    }

    /// What `rest` starts with, after the code `before`.
    fn next(&self, rest: &str, before: &str, open: &mut Open) -> Next {
        if matches!(self.family, Family::Page | Family::Component)
            && let Some(next) = page(rest, before, self.family == Family::Component, open)
        {
            return next;
        }
        // Elsewhere a `#` may be inside a word: `$#`, `${a#b}`, an anchor in a URL.
        if rest.starts_with(self.comment)
            && !(self.is_script() && in_url(before))
            && (self.family != Family::Spaced
                || before.chars().next_back().is_none_or(char::is_whitespace))
        {
            return Next::Comment(rest.find('\n').unwrap_or(rest.len()));
        }
        for (start, end) in self.blocks {
            if let Some(inside) = rest.strip_prefix(start) {
                let end = inside.find(end).map(|n| start.len() + n + end.len());
                return Next::Comment(end.unwrap_or(rest.len()));
            }
        }
        let special = match self.family {
            Family::Rust => rust_text(rest, before, open),
            Family::Script | Family::Page | Family::Component => script_text(rest, before, open),
            Family::Jvm | Family::Spaced | Family::Other => None,
        };
        if let Some(len) = special {
            return Next::Text(len);
        }
        for quote in self.quotes {
            if !rest.starts_with(quote.mark) {
                continue;
            }
            let len = if quote.lines {
                open.once(quote.mark, || quote.len(rest))
            } else {
                quote.len(rest)
            };
            if let Some(len) = len {
                return Next::Text(len);
            }
        }
        let mut chars = rest.chars();
        let first = chars.next().map_or(1, char::len_utf8);
        if rest.starts_with('\\') {
            return Next::Code(first + chars.next().map_or(0, char::len_utf8));
        }
        Next::Code(first)
    }
}

/// Whether `before` ends as an address does before its slashes, which markup may hold as it is.
fn in_url(before: &str) -> bool {
    ["http:", "https:"].iter().any(|s| before.ends_with(s))
}

/// What a page's `rest` starts with outside its scripts and styles, and outside its braces when
/// those hold `code`; None inside one, where it reads as a script does.
fn page(rest: &str, before: &str, code: bool, open: &mut Open) -> Option<Next> {
    match open.script {
        Some("}") => {
            // A template inside the braces has braces of its own.
            if !open.templates.is_empty() {
                return None;
            }
            match rest.chars().next()? {
                '{' => open.braces += 1,
                '}' if open.braces == 0 => *open = Open::default(),
                '}' => open.braces -= 1,
                _ => return None,
            }
            return Some(Next::Code(1));
        }
        Some(end) => {
            if rest.starts_with(end) {
                *open = Open::default();
                return Some(Next::Code(end.len()));
            }
            // A comment ends with its script, also on one line.
            if end.starts_with('<') && rest.starts_with("//") && !in_url(before) {
                let line = rest.split('\n').next().unwrap_or_default();
                return Some(Next::Comment(line.find(end).unwrap_or(line.len())));
            }
            return None;
        }
        None => {}
    }
    // Svelte ends a block with `{/if}`, whose slash starts no regular expression.
    if code && let Some(name) = rest.strip_prefix("{/") {
        let after = name.trim_start_matches(|c: char| c.is_ascii_lowercase());
        if after.len() < name.len() && after.trim_start().starts_with('}') {
            return Some(Next::Code("{/".len()));
        }
    }
    for (start, end) in [
        ("<script", "</script"),
        ("<style", "</style"),
        ("---", "---"),
        ("{", "}"),
    ] {
        let here = match start {
            // Astro's script is what its first lines fence.
            "---" => before.is_empty(),
            "{" => code,
            _ => true,
        };
        if here && rest.starts_with(start) {
            open.script = Some(end);
            return Some(Next::Code(start.len()));
        }
    }
    if let Some(inside) = rest.strip_prefix("<!--") {
        let end = inside.find("-->").map(|n| n + "<!---->".len());
        return Some(Next::Comment(end.unwrap_or(rest.len())));
    }
    Some(Next::Code(rest.chars().next().map_or(1, char::len_utf8)))
}

impl Quote {
    /// How long the string is that `rest` starts with. A mark that nothing closes, for most
    /// strings on its own line, starts none, as an apostrophe in prose.
    fn len(&self, rest: &str) -> Option<usize> {
        let mut at = self.mark.len();
        while let Some(left) = rest.get(at..).filter(|l| !l.is_empty()) {
            if left.starts_with(self.mark) {
                return Some(at + self.mark.len());
            }
            let mut chars = left.chars();
            let c = chars.next()?;
            if c == '\n' && !self.lines {
                return None;
            }
            at += c.len_utf8();
            if c == '\\' && self.escapes {
                at += chars.next().map_or(0, char::len_utf8);
            }
        }
        None
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The length of the raw string or the character `rest` starts with; a lifetime is neither.
fn rust_text(rest: &str, before: &str, open: &mut Open) -> Option<usize> {
    if let Some(inside) = rest.strip_prefix('\'') {
        let mut chars = inside.chars();
        let c = chars.next()?;
        if c == '\\' {
            let escaped = chars.next()?;
            let from = 2 + escaped.len_utf8();
            return Some(from + rest.get(from..)?.find('\'')? + 1);
        }
        return (chars.next()? == '\'').then(|| c.len_utf8() + 2);
    }
    if before.chars().next_back().is_some_and(is_word) {
        return None;
    }
    let raw = rest.strip_prefix(['b', 'c']).unwrap_or(rest);
    let marks = raw.strip_prefix('r')?;
    let inside = marks.trim_start_matches('#');
    let hashes = marks.len() - inside.len();
    let close = format!("\"{}", "#".repeat(hashes));
    let text = inside.strip_prefix('"')?;
    let end = open.once(&format!("r{close}"), || text.find(&close))?;
    Some(rest.len() - inside.len() + 1 + end + close.len())
}

/// The length of the stretch of a template or the regular expression `rest` starts with.
fn script_text(rest: &str, before: &str, open: &mut Open) -> Option<usize> {
    match rest.chars().next()? {
        '`' if open.unclosed.contains("`") => None,
        '`' => {
            let len = template(rest, &mut open.templates);
            if len.is_none() {
                open.unclosed.insert("`".into());
            }
            len
        }
        '{' => {
            if let Some(braces) = open.templates.last_mut() {
                *braces += 1;
            }
            None
        }
        '}' => match open.templates.last_mut()? {
            0 => {
                open.templates.pop();
                template(rest, &mut open.templates)
            }
            braces => {
                *braces -= 1;
                None
            }
        },
        // The end of a tag, `<a b={c} />`.
        '/' if rest.starts_with("/>") => None,
        '/' => {
            let before = before.trim_end();
            let starts = before.is_empty()
                || before.ends_with("=>")
                || before.ends_with("return")
                || before.ends_with(['(', ',', '=', ':', '[', '!', '&', '|', '?', '{', '}', ';']);
            starts.then(|| regex(rest)).flatten()
        }
        _ => None,
    }
}

/// The length of a template's text from its mark (or the brace that ends the code in it) up to
/// its end or the next code in it.
fn template(rest: &str, templates: &mut Vec<usize>) -> Option<usize> {
    let mut at = 1;
    while let Some(left) = rest.get(at..).filter(|l| !l.is_empty()) {
        if left.starts_with("${") {
            templates.push(0);
            return Some(at + 2);
        }
        let mut chars = left.chars();
        let c = chars.next()?;
        at += c.len_utf8();
        match c {
            '`' => return Some(at),
            '\\' => at += chars.next().map_or(0, char::len_utf8),
            _ => {}
        }
    }
    None
}

fn regex(rest: &str) -> Option<usize> {
    /// Longer than any a person writes; without an end every `/` of a long line reads it all.
    const LONGEST: usize = 1000;
    let mut class = false;
    let mut chars = rest.char_indices().skip(1).take(LONGEST);
    while let Some((at, c)) = chars.next() {
        match c {
            '\n' => return None,
            '\\' => {
                chars.next();
            }
            '[' => class = true,
            ']' => class = false,
            '/' if !class => return Some(at + 1),
            _ => {}
        }
    }
    None
}

/// The linters a rule named in one of these comments may be of.
type Tools = &'static [Tool];

const RUST: Tools = &[Tool::Clippy, Tool::Rustc];
const ESLINT: Tools = &[Tool::Eslint, Tool::Oxlint];

/// What one comment or attribute silences.
struct Silenced {
    /// Whose words these are: only the same tool's take the place of ones that were there.
    by: &'static str,
    /// It holds for the whole file, not for one place in it.
    file: bool,
    tools: Tools,
    /// Each rule it names.
    rules: Vec<Rule>,
}

/// The lints of rustc's group `unused`.
const UNUSED: &[&str] = &[
    "dead_code",
    "map_unit_fn",
    "path_statements",
    "redundant_semicolons",
    "unreachable_cfg_select_predicates",
    "unreachable_code",
    "unreachable_patterns",
    "unused_allocation",
    "unused_assignments",
    "unused_attributes",
    "unused_braces",
    "unused_doc_comments",
    "unused_extern_crates",
    "unused_features",
    "unused_imports",
    "unused_labels",
    "unused_macro_rules",
    "unused_macros",
    "unused_must_use",
    "unused_mut",
    "unused_parens",
    "unused_unsafe",
    "unused_variables",
    "unused_visibilities",
];

#[derive(Clone)]
struct Rule {
    /// As it is written; none for every rule.
    name: Option<String>,
    /// It is a group of rules, or all of them.
    every: bool,
}

impl Rule {
    fn every() -> Rule {
        Rule {
            name: None,
            every: true,
        }
    }

    fn group(name: &str) -> Rule {
        Rule {
            name: Some(name.into()),
            every: true,
        }
    }

    fn of(name: &str) -> Rule {
        if name == "all" {
            return Rule::every();
        }
        Rule {
            name: Some(name.into()),
            every: false,
        }
    }

    /// Whether `old` names this rule, or a group it is known to be in.
    fn within(&self, old: &Rule) -> bool {
        let (Some(name), Some(group)) = (&self.name, &old.name) else {
            return old.name.is_none();
        };
        name == group
            || group == "warnings"
            || (group == "unused" && UNUSED.contains(&name.as_str()))
            || (old.every
                && name
                    .strip_prefix(group.as_str())
                    .is_some_and(|rest| rest.starts_with('/')))
    }

    /// Whether this one lint of clippy's may be all that is left of the group `old`: which of
    /// its groups a lint is in is not known here.
    fn left_of(&self, old: &Rule) -> bool {
        let clippy = |rule: &Rule| {
            let name = rule.name.as_deref();
            name.is_some_and(|n| n.starts_with("clippy::"))
        };
        old.every && !self.every && clippy(old) && clippy(self)
    }
}

/// The rules `names` lists, or every rule when it lists none.
fn listed<'a>(names: impl Iterator<Item = &'a str>) -> Vec<Rule> {
    let rules: Vec<Rule> = names
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(Rule::of)
        .collect();
    if rules.is_empty() {
        vec![Rule::every()]
    } else {
        rules
    }
}

/// What follows `word` in `said`, when `said` starts with it as a whole word.
fn after<'a>(said: &'a str, word: &str) -> Option<&'a str> {
    let rest = said.strip_prefix(word)?;
    rest.chars()
        .next()
        .is_none_or(|c| !is_word(c) && c != '-')
        .then_some(rest)
}

/// `rest` after `word` in any case.
fn after_any_case<'a>(said: &'a str, word: &str) -> Option<&'a str> {
    let (start, _) = said.split_at_checked(word.len())?;
    start
        .eq_ignore_ascii_case(word)
        .then(|| after(said, start))
        .flatten()
}

/// `a, b` of `[a, b]`; empty without brackets.
fn bracketed(rest: &str) -> &str {
    rest.trim_start()
        .strip_prefix('[')
        .and_then(|r| r.split(']').next())
        .unwrap_or_default()
}

/// The words of `rest` up to the first space.
fn first_word(rest: &str) -> &str {
    rest.split_whitespace().next().unwrap_or_default()
}

fn is_code(word: &str) -> bool {
    let digits = word.trim_start_matches(|c: char| c.is_ascii_uppercase());
    digits.len() < word.len() && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// What silences `rules`, in one place.
fn here(by: &'static str, tools: Tools, rules: Vec<Rule>) -> Option<Silenced> {
    (!rules.is_empty()).then_some(Silenced {
        by,
        file: false,
        tools,
        rules,
    })
}

/// What silences `rules`, in the whole file when `file`.
fn there(file: bool, by: &'static str, tools: Tools, rules: Vec<Rule>) -> Option<Silenced> {
    here(by, tools, rules).map(|s| Silenced { file, ..s })
}

/// What a comment in a file ending in `extension` silences, from its first word on.
fn comment(said: &str, extension: &str) -> Option<Silenced> {
    match extension {
        "py" | "pyi" => python(said),
        "go" => {
            let rest = after(said, "nolint")?;
            let mut names = Vec::new();
            // The list ends with the first name that has more words behind it.
            for name in rest.strip_prefix(':').unwrap_or_default().split(',') {
                names.push(first_word(name));
                if name.split_whitespace().nth(1).is_some() {
                    break;
                }
            }
            here("nolint", &[Tool::Golangci], listed(names.into_iter()))
        }
        "dart" => {
            let whole = said.strip_prefix("ignore_for_file:");
            let rest = whole.or_else(|| said.strip_prefix("ignore:"))?;
            let mut rules = listed(rest.split(',').map(first_word));
            for rule in &mut rules {
                if rule.name.as_deref() == Some("type=lint") {
                    *rule = Rule::every();
                }
            }
            there(whole.is_some(), "dart", &[Tool::Dart], rules)
        }
        "swift" => {
            let rest = said.strip_prefix("swiftlint:disable")?;
            let line = [":next", ":this", ":previous"]
                .iter()
                .find_map(|at| rest.strip_prefix(at));
            let names = listed(line.unwrap_or(rest).split_whitespace());
            there(line.is_none(), "swiftlint", &[], names)
        }
        "sh" | "bash" | "zsh" => {
            let rest = after(said, "shellcheck")?.trim_start();
            let names = first_word(rest.strip_prefix("disable=")?);
            here("shellcheck", &[], listed(names.split(',')))
        }
        "yml" | "yaml" => {
            if let Some(rest) = said.strip_prefix("zizmor:") {
                let rest = after(rest.trim_start(), "ignore")?;
                return here("zizmor", &[], listed(bracketed(rest).split(',')));
            }
            let rest = after(said, "yamllint")?.trim_start();
            let line = after(rest, "disable-line");
            let names = line
                .or_else(|| after(rest, "disable"))?
                .split_whitespace()
                .filter_map(|n| n.strip_prefix("rule:"));
            there(line.is_none(), "yamllint", &[], listed(names))
        }
        "toml" | "rs" | "kt" | "kts" | "java" => None,
        _ => web(said),
    }
}

fn python(said: &str) -> Option<Silenced> {
    for tool in ["type:", "pyright:", "ty:"] {
        if let Some(rest) = said
            .strip_prefix(tool)
            .and_then(|r| after(r.trim_start(), "ignore"))
        {
            return here("type", &[], listed(bracketed(rest).split(',')));
        }
    }
    if let Some(rest) = said.strip_prefix("mypy:") {
        after(rest.trim_start(), "ignore-errors")?;
        return there(true, "type", &[], vec![Rule::every()]);
    }
    if let Some(rest) = said.strip_prefix("pylint:") {
        let rest = rest.trim_start();
        if after(rest, "skip-file").is_some() {
            return there(true, "pylint", &[], vec![Rule::every()]);
        }
        let names = rest
            .strip_prefix("disable-next")
            .or_else(|| rest.strip_prefix("disable"))?
            .trim_start()
            .strip_prefix('=')?;
        return here("pylint", &[], listed(names.split(',').map(first_word)));
    }
    let ruff = said.strip_prefix("ruff:").map(str::trim_start);
    if let Some(rest) = ruff {
        for (word, file) in [("file-ignore", true), ("disable", false), ("ignore", false)] {
            if let Some(rest) = after(rest, word) {
                let codes = listed(bracketed(rest).split(','));
                return there(file, "ruff", &[Tool::Ruff], codes);
            }
        }
    }
    let whole = ruff.or_else(|| said.strip_prefix("flake8:").map(str::trim_start));
    let rest = after_any_case(whole.unwrap_or(said), "noqa")?;
    let codes = rest.trim_start().strip_prefix(':').unwrap_or_default();
    let codes = codes
        .split([',', ' '])
        .filter(|c| !c.is_empty())
        .take_while(|c| is_code(c));
    there(whole.is_some(), "noqa", &[Tool::Ruff], listed(codes))
}

/// What a comment in a script, a style sheet or a page silences.
fn web(said: &str) -> Option<Silenced> {
    if after(said, "@ts-nocheck").is_some() {
        return there(true, "ts", &[], vec![Rule::every()]);
    }
    if after(said, "@ts-ignore").is_some() || after(said, "@ts-expect-error").is_some() {
        return here("ts", &[], vec![Rule::every()]);
    }
    if let Some(rest) = after(said, "svelte-ignore") {
        // Without a code Svelte silences nothing; words after the codes are prose.
        let codes = rest
            .split([',', ' ', '\n'])
            .filter(|c| !c.is_empty())
            .take_while(|c| c.contains(['_', '-']));
        return here("svelte", &[], codes.map(Rule::of).collect());
    }
    if let Some(rest) = said.strip_prefix("biome-ignore") {
        let whole = after(rest, "-all");
        let rest = whole
            .or_else(|| after(rest, "-start"))
            .or_else(|| after(rest, ""))?;
        // Only lints: what the formatter leaves alone hides nothing.
        let names = rest.split(':').next().unwrap_or_default();
        let rules = names
            .split_whitespace()
            .filter_map(|n| n.split('(').next())
            .filter_map(|n| match n.split('/').collect::<Vec<_>>()[..] {
                ["lint"] => Some(Rule::every()),
                ["lint", _] => Some(Rule::group(n)),
                ["lint", ..] => Some(Rule::of(n)),
                _ => None,
            });
        return there(whole.is_some(), "biome", &[Tool::Biome], rules.collect());
    }
    // More words than a name are prose, and silence no rule there is.
    let is_name = |n: &&str| !n.is_empty() && !n.contains(char::is_whitespace);
    if let Some(rest) = after(said, "eslint") {
        // `eslint no-debugger: "off"` sets the level of a rule for the file.
        let quotes = ['"', '\'', '[', ']', ' '];
        let off = rest.split(',').filter_map(|entry| {
            let (name, level) = entry.rsplit_once(':')?;
            matches!(level.trim().trim_matches(quotes), "off" | "0")
                .then(|| name.trim().trim_matches(quotes))
        });
        let rules = off.filter(is_name).map(Rule::of).collect();
        return there(true, "eslint", ESLINT, rules);
    }
    let (by, tools, rest) = [
        ("eslint", "eslint-disable", ESLINT),
        ("eslint", "oxlint-disable", ESLINT),
        ("stylelint", "stylelint-disable", &[]),
    ]
    .iter()
    .find_map(|(by, word, tools)| Some((*by, *tools, said.strip_prefix(word)?)))?;
    let line = after(rest, "-next-line").or_else(|| after(rest, "-line"));
    let names = line.or_else(|| after(rest, ""))?;
    let names = names.split("--").next().unwrap_or_default();
    let rules = if names.trim().is_empty() {
        vec![Rule::every()]
    } else {
        let names = names.split(',').map(str::trim).filter(is_name);
        names.map(Rule::of).collect()
    };
    there(line.is_none(), by, tools, rules)
}

/// What an annotation silences that names `name`. detekt takes its own name before a rule's, a
/// rule set's name and `all`.
fn suppressed(name: &str) -> Rule {
    let own = name
        .strip_prefix("detekt")
        .map_or(name, |n| n.trim_start_matches([':', '.']));
    match own {
        "" | "all" | "ktlint" => Rule::every(),
        "comments" | "complexity" | "coroutines" | "empty-blocks" | "exceptions" | "naming"
        | "performance" | "potential-bugs" | "style" => Rule::group(name),
        _ => Rule::of(name),
    }
}

/// Whether a lint named in Rust is a group of them.
fn is_group(lint: &str) -> bool {
    lint.starts_with("rust_20")
        || matches!(
            lint,
            "warnings"
                | "unused"
                | "nonstandard_style"
                | "future_incompatible"
                | "keyword_idents"
                | "let_underscore"
                | "rustdoc::all"
                | "clippy::all"
                | "clippy::cargo"
                | "clippy::complexity"
                | "clippy::correctness"
                | "clippy::nursery"
                | "clippy::pedantic"
                | "clippy::perf"
                | "clippy::restriction"
                | "clippy::style"
                | "clippy::suspicious"
        )
}

/// One rule silenced at one place of a file.
#[derive(Clone)]
struct Found {
    path: String,
    line: u32,
    /// The line its comment or attribute starts on, which may name each rule on a line of its own.
    start: u32,
    by: &'static str,
    file: bool,
    tools: Tools,
    rule: Rule,
    /// It holds only for tests: under `cfg(test)`, or in a file that is all test code.
    test: bool,
    /// The condition of the `cfg_attr` it is in; empty outside one.
    when: String,
    /// The line of code it is about, which goes with it when it moves.
    about: String,
}

impl Found {
    /// Whether `old` silences exactly this.
    fn same(&self, old: &Found) -> bool {
        self.within(old)
            && self.file == old.file
            && self.rule.name == old.rule.name
            && self.test == old.test
            && self.when == old.when
    }

    /// Whether this is `old` with its code in another file. A module of tests that gets a file
    /// of its own (`for_tests`) leaves its `cfg(test)` behind, and what held for the module holds
    /// for the file.
    fn taken(&self, old: &Found, for_tests: bool) -> bool {
        let as_there = Found {
            file: false,
            test: true,
            ..self.clone()
        };
        self.moved(old) && (self.same(old) || (for_tests && old.test && as_there.within(old)))
    }

    /// Whether `old` silences this and maybe more, where both are in one place.
    fn within(&self, old: &Found) -> bool {
        self.rule.within(&old.rule) && self.holds_within(old)
    }

    /// Whether this holds nowhere that `old` does not, whatever rules they name.
    fn holds_within(&self, old: &Found) -> bool {
        self.by == old.by
            && (old.file || !self.file)
            && (self.test || !old.test)
            && (old.when.is_empty() || self.when == old.when)
    }

    /// Whether both are about the same code, wherever that is now.
    fn moved(&self, old: &Found) -> bool {
        self.about == old.about
    }
}

impl Source<'_> {
    fn line(&self, at: usize) -> u32 {
        u32::try_from(self.lines.partition_point(|start| *start <= at)).unwrap_or(u32::MAX)
    }

    /// What is before `at` on its line.
    fn own(&self, at: usize) -> &str {
        let line = self.lines.partition_point(|start| *start <= at);
        let start = line.checked_sub(1).and_then(|n| self.lines.get(n));
        self.text
            .get(start.copied().unwrap_or_default()..at)
            .unwrap_or_default()
            .trim()
    }

    /// The code a comment or attribute that spans `at` is about: what is before it on its line,
    /// else the next line with a word on it. The bracket a comment in JSX is in says nothing.
    fn about(&self, at: &Range<usize>) -> String {
        let own = self.own(at.start);
        if !own.trim_start_matches(['{', '(', '[']).is_empty() {
            return own.into();
        }
        let after = self.text.get(at.end..).unwrap_or_default();
        after
            .lines()
            .map(str::trim)
            .find(|l| l.contains(is_word))
            .unwrap_or_default()
            .into()
    }

    /// From just after an opening bracket at `from` to the one that closes it.
    fn closed(&self, from: usize) -> Option<Range<usize>> {
        let mut depth = 0_usize;
        for (n, c) in self.code.get(from..)?.char_indices() {
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' if depth == 0 => return Some(from..from + n),
                ')' | ']' | '}' => depth -= 1,
                _ => {}
            }
        }
        None
    }

    fn comments(&self, path: &str, found: &mut Vec<Found>) {
        let extension = extension(path);
        for at in &self.comments {
            let text = self.text.get(at.clone()).unwrap_or_default();
            let after_code = !self.own(at.start).is_empty();
            let mut all = Vec::new();
            for part in parts(text, extension == "py" || extension == "pyi") {
                let said = part.trim_start_matches(['*', '!', '/', '#']).trim_start();
                all.extend(comment(said, extension).filter(|s| {
                    // Alone on its line there is nothing for it to silence.
                    after_code || s.file || s.by != "noqa"
                }));
                if !after_code {
                    break;
                }
            }
            // These silence what is found on their own line, wherever they are in a comment.
            let secrets = ["gitleaks:allow", "betterleaks:allow", "trufflehog:ignore"];
            if after_code && secrets.iter().any(|allow| text.contains(allow)) {
                all.extend(here("secrets", &[], vec![Rule::every()]));
            }
            for silenced in all {
                for rule in silenced.rules {
                    found.push(Found {
                        path: path.into(),
                        line: self.line(at.start),
                        start: self.line(at.start),
                        by: silenced.by,
                        file: silenced.file,
                        tools: silenced.tools,
                        rule,
                        test: false,
                        when: String::new(),
                        about: self.about(at),
                    });
                }
            }
        }
    }

    /// The code that is only there for tests: each item under `#[cfg(test)]`, `#[test]` or
    /// another crate's `#[tokio::test]`, with every attribute above it.
    fn tests(&self) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        for word in ["#[cfg(test)]", "#[test]", "::test]", "::test("] {
            for (at, _) in self.code.match_indices(word) {
                let start = if word.starts_with("::") {
                    self.code.get(..at).and_then(|c| c.rfind("#["))
                } else {
                    Some(at)
                };
                let attribute = start.and_then(|start| self.closed(start + 2));
                // `crate::test(1)` is a call, in no attribute.
                let (Some(start), Some(attribute)) = (start, attribute.filter(|a| at < a.end))
                else {
                    continue;
                };
                if let Some(body) = self.body(attribute.end + 1) {
                    found.push(self.attributes_above(start)..body.end);
                }
            }
        }
        if self.code.contains("#![cfg(test)]") {
            found.push(0..self.code.len());
        }
        found
    }

    /// Where the modules under `#[cfg(test)]` are that this file, the one at `path`, declares:
    /// each file it may be, without its extension.
    fn test_modules(&self, path: &Path) -> BTreeSet<PathBuf> {
        let folder = path.parent().unwrap_or(path);
        let named = |path: &Path, names: &[&str]| {
            let name = path.file_stem().and_then(|n| n.to_str());
            name.is_some_and(|n| names.contains(&n))
        };
        // Only the root of a crate or a folder has its modules beside it.
        let root = named(path, &["lib", "main", "mod"])
            || named(folder, &["bin", "examples", "benches", "tests"]);
        let mut found = BTreeSet::new();
        for (at, cfg) in self.code.match_indices("#[cfg(test)]") {
            let item = self.attributes_below(at + cfg.len());
            let rest = self.code.get(item..).unwrap_or_default();
            let head = rest.split([';', '{']).next().unwrap_or_default();
            let mut words = head.split_whitespace().rev();
            let (Some(name), Some("mod")) = (words.next(), words.next()) else {
                continue;
            };
            let attributes = self.text.get(self.attributes_above(at)..item);
            let file = attributes
                .and_then(|a| a.split_once("#[path"))
                .and_then(|(_, path)| path.split('"').nth(1));
            if let Some(file) = file {
                found.insert(plain(&folder.join(file)).with_extension(""));
            } else {
                if root {
                    found.insert(folder.join(name));
                }
                found.insert(path.with_extension("").join(name));
            }
        }
        found
    }

    /// Where the item starts that the attributes from `at` on are of.
    fn attributes_below(&self, mut at: usize) -> usize {
        loop {
            let rest = self.code.get(at..).unwrap_or_default().trim_start();
            let start = self.code.len() - rest.len();
            let attribute = rest.strip_prefix("#[").and_then(|_| self.closed(start + 2));
            let Some(attribute) = attribute else {
                return start;
            };
            at = attribute.end + 1;
        }
    }

    /// The braces of the item that starts at `from`; None for one that ends without any.
    fn body(&self, from: usize) -> Option<Range<usize>> {
        let mut depth = 0_usize;
        for (n, c) in self.code.get(from..)?.char_indices() {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => depth = depth.saturating_sub(1),
                '{' if depth == 0 => return self.closed(from + n + 1),
                ';' if depth == 0 => return None,
                _ => {}
            }
        }
        None
    }

    /// Where the first of the attributes starts that are right above the one at `at`, over any
    /// comments between them.
    fn attributes_above(&self, mut at: usize) -> usize {
        while let Some(start) = self.attribute_before(at) {
            at = start;
        }
        at
    }

    /// Where the attribute of an item starts that ends just before `at`.
    fn attribute_before(&self, at: usize) -> Option<usize> {
        let inside = self.code.get(..at)?.trim_end().strip_suffix(']')?;
        let mut depth = 0_usize;
        let open = inside.char_indices().rev().find_map(|(n, c)| {
            match c {
                ']' => depth += 1,
                '[' if depth == 0 => return Some(n),
                '[' => depth -= 1,
                _ => {}
            }
            None
        })?;
        let mark = open.checked_sub(1)?;
        (self.code.get(mark..open)? == "#").then_some(mark)
    }

    /// `#[allow(..)]` and `#[expect(..)]`, also under a `cfg_attr`.
    fn attributes(&self, path: &str, found: &mut Vec<Found>) {
        let tests = self.tests();
        for (at, _) in self.code.match_indices('#') {
            let rest = self.code.get(at + 1..).unwrap_or_default();
            // An inner one on an indent is of the module or function it is in.
            let file = rest.starts_with("![")
                && self
                    .text
                    .get(..at)
                    .is_none_or(|b| b.is_empty() || b.ends_with('\n'));
            let open = if rest.starts_with("![") {
                at + 3
            } else if rest.starts_with('[') {
                at + 2
            } else {
                continue;
            };
            let Some(inside) = self.closed(open) else {
                continue;
            };
            let attribute = self.code.get(inside.clone()).unwrap_or_default();
            let conditional = attribute.trim_start().strip_prefix("cfg_attr(");
            let test = conditional.is_some_and(|c| after(c.trim_start(), "test").is_some())
                || tests.iter().any(|t| t.contains(&at));
            let when = conditional.map_or_else(String::new, |c| {
                let start = inside.end - c.len();
                self.condition(start).unwrap_or_default()
            });
            // Many items have the same other attributes.
            let whole = at..self.attributes_below(inside.end + 1);
            for word in ["allow(", "expect("] {
                for (n, _) in attribute.match_indices(word) {
                    let lead = attribute.get(..n).unwrap_or_default();
                    if lead.chars().next_back().is_some_and(is_word)
                        || (conditional.is_none() && !lead.trim().is_empty())
                    {
                        continue;
                    }
                    let Some(names) = self.closed(inside.start + n + word.len()) else {
                        continue;
                    };
                    let mut from = names.start;
                    for name in self.code.get(names).unwrap_or_default().split(',') {
                        let lint = name.trim();
                        if !lint.is_empty() && !lint.contains('=') {
                            found.push(Found {
                                path: path.into(),
                                line: self.line(from + name.len() - name.trim_start().len()),
                                start: self.line(at),
                                by: "rust",
                                file,
                                tools: RUST,
                                rule: Rule {
                                    name: Some(lint.into()),
                                    every: is_group(lint),
                                },
                                test,
                                when: when.clone(),
                                about: self.about(&whole),
                            });
                        }
                        from += name.len() + 1;
                    }
                }
            }
        }
    }

    /// The first argument that starts at `from`, with single spaces.
    fn condition(&self, from: usize) -> Option<String> {
        let mut depth = 0_usize;
        let code = self.code.get(from..)?;
        let end = code.char_indices().find_map(|(n, c)| {
            match c {
                '(' => depth += 1,
                ')' => depth = depth.checked_sub(1)?,
                ',' if depth == 0 => return Some(n),
                _ => {}
            }
            None
        })?;
        let words = self.text.get(from..from + end)?.split_whitespace();
        Some(words.collect::<Vec<_>>().join(" "))
    }

    /// `@Suppress("..")` and `@SuppressWarnings("..")`, also `@file:Suppress` and with their
    /// package before them.
    fn annotations(&self, path: &str, found: &mut Vec<Found>) {
        for word in ["Suppress(", "SuppressWarnings("] {
            for (at, _) in self.code.match_indices(word) {
                let before = self.code.get(..at).unwrap_or_default();
                let lead = before.trim_end_matches(|c: char| is_word(c) || c == '.' || c == ':');
                let Some(names) = self.closed(at + word.len()) else {
                    continue;
                };
                if !lead.ends_with('@') {
                    continue;
                }
                let start = lead.len() - 1;
                let whole = start..names.end + 1;
                let names = self.text.get(names).unwrap_or_default();
                for name in names.split('"').skip(1).step_by(2) {
                    found.push(Found {
                        path: path.into(),
                        line: self.line(start),
                        start: self.line(start),
                        by: "suppress",
                        file: before.ends_with("@file:"),
                        tools: &[Tool::Detekt, Tool::Ktlint],
                        rule: suppressed(name),
                        test: false,
                        when: String::new(),
                        about: self.about(&whole),
                    });
                }
            }
        }
    }
}

/// What a comment may say to a linter, a tool each: all of it, for a block its last line too,
/// where TypeScript looks, and in Python what follows each further `#`.
fn parts(text: &str, python: bool) -> Vec<&str> {
    let block = ["/*", "<!--"]
        .iter()
        .find_map(|open| text.strip_prefix(open))
        .map(|t| t.trim_end_matches("*/").trim_end_matches("-->").trim());
    match block {
        Some(text) => {
            let last = text.rsplit('\n').next().map(str::trim);
            let last = last.filter(|l| *l != text && l.contains("@ts-"));
            last.into_iter().chain([text]).collect()
        }
        None if python => text.split('#').skip(1).map(str::trim).collect(),
        None => vec![text.trim()],
    }
}

/// Words that end what a comment of the same tool before them silences, so that is not the
/// whole file.
const ENDS: &[(&str, &str)] = &[
    ("eslint-enable", "eslint"),
    ("oxlint-enable", "eslint"),
    ("stylelint-enable", "stylelint"),
    ("swiftlint:enable", "swiftlint"),
    ("yamllint enable", "yamllint"),
];

/// Whether a comment in `text` from `line` on ends `found`: one that names its rule, or none.
fn ended(found: &Found, text: &str) -> bool {
    let rest = text.lines().skip(found.line as usize - 1);
    let mut ends = rest.flat_map(|line| {
        let of_tool = ENDS.iter().filter(|(_, by)| *by == found.by);
        of_tool.filter_map(move |(word, _)| line.split_once(word))
    });
    ends.any(|(_, names)| {
        let names = names.split("*/").next().unwrap_or_default();
        let names = names.split("--").next().unwrap_or_default();
        let mut names = names
            .split([',', ' '])
            .map(|n| n.trim().trim_start_matches("rule:"))
            .filter(|n| !n.is_empty())
            .peekable();
        names.peek().is_none()
            || found.rule.name.is_none()
            || names.any(|n| n == "all" || Some(n) == found.rule.name.as_deref())
    })
}

/// Every suppression in `text`, the file at `path`, from its top down.
fn read(path: &str, text: &str) -> Vec<Found> {
    let Some(syntax) = syntax(path) else {
        return Vec::new();
    };
    let source = syntax.read(text);
    let mut found = Vec::new();
    source.comments(path, &mut found);
    match syntax.family {
        Family::Rust => source.attributes(path, &mut found),
        Family::Jvm => source.annotations(path, &mut found),
        Family::Script | Family::Page | Family::Component | Family::Spaced | Family::Other => {}
    }
    if ENDS.iter().any(|(end, _)| text.contains(end)) {
        for f in found.iter_mut().filter(|f| f.file) {
            f.file = !ended(f, text);
        }
    }
    found.sort_by_key(|f| f.line);
    found
}

/// Takes out of `now` and `before` each pair that `is` the same one.
fn pair(now: &mut Vec<Found>, before: &mut Vec<Found>, is: impl Fn(&Found, &Found) -> bool) {
    now.retain(|new| {
        let old = before.iter().position(|old| is(new, old));
        if let Some(old) = old {
            before.remove(old);
        }
        old.is_none()
    });
}

/// Tools whose comment for a whole file holds only from its own line on.
const FROM_HERE: &[&str] = &["eslint", "stylelint", "swiftlint", "yamllint"];

/// Takes out of `now`, what a file silences, all it silenced before too, and gives what it no
/// longer does. `was` and `is` are its text before and now, `old` what it silenced.
fn kept(now: &mut Vec<Found>, mut old: Vec<Found>, was: &str, is: &str) -> Vec<Found> {
    if old.is_empty() {
        return old;
    }
    let (was, is) = crate::text::places(was, is);
    let at = |places: &[usize], line: u32| places.get(line as usize - 1).copied();
    let in_place = |new: &Found, old: &Found| at(&is, new.line) == at(&was, old.line);
    let reaches = |old: &Found, new: &Found| {
        old.file && (!FROM_HERE.contains(&old.by) || at(&was, old.line) <= at(&is, new.line))
    };
    let whole: Vec<Found> = old.iter().filter(|f| f.file).cloned().collect();
    // One that stayed first, then one that went with its code, so that of two alike the new
    // one is left.
    pair(now, &mut old, |new, old| {
        new.same(old) && new.moved(old) && in_place(new, old)
    });
    pair(now, &mut old, |new, old| new.same(old) && new.moved(old));
    pair(now, &mut old, |new, old| {
        new.same(old) && (in_place(new, old) || reaches(old, new))
    });
    // What the whole file silenced already is not new in one place of it.
    now.retain(|new| !whole.iter().any(|old| new.within(old) && reaches(old, new)));
    // Nor is what is narrower than the one it took the place of: one old for one comment or
    // attribute, which may name several rules now.
    old.retain(|old| {
        let covers = |new: &Found| {
            (new.within(old) || (new.rule.left_of(&old.rule) && new.holds_within(old)))
                && (in_place(new, old) || new.moved(old))
        };
        let Some(start) = now.iter().find(|new| covers(new)).map(|new| new.start) else {
            return true;
        };
        now.retain(|new| new.start != start || !covers(new));
        false
    });
    old
}

/// Whether Rust's integration tests are where `path` is, all of it test code.
fn beside_the_source(path: &str) -> bool {
    path.split('/').any(|folder| folder == "tests")
}

/// `path` without the `.` and `..` in it.
fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                plain.pop();
            }
            Component::Prefix(_) | Component::RootDir | Component::Normal(_) => plain.push(part),
        }
    }
    plain
}

/// Where the modules only tests have are that `text`, the file at `path`, declares.
fn test_modules(path: &str, text: &str) -> BTreeSet<PathBuf> {
    match syntax(path) {
        Some(syntax) if syntax.family == Family::Rust => {
            syntax.read(text).test_modules(Path::new(path))
        }
        _ => BTreeSet::new(),
    }
}

/// The files that may declare the module `path` is, or one it is in.
fn declaring(path: &str) -> impl Iterator<Item = PathBuf> {
    Path::new(path).ancestors().skip(1).flat_map(|folder| {
        let inside = ["lib.rs", "main.rs", "mod.rs"].map(|file| folder.join(file));
        inside.into_iter().chain([folder.with_extension("rs")])
    })
}

/// The suppressions of the worktree the base commit does not have, by file and line.
fn new(config: &Config, wt: &Worktree) -> Result<Vec<Found>> {
    let base =
        |path: &str| -> Result<String> { Ok(wt.git.lossy_at(&wt.base, path)?.unwrap_or_default()) };
    let same = wt.git.same_content(&wt.base)?;
    let mut now: BTreeMap<&str, (Vec<Found>, String)> = BTreeMap::new();
    let mut for_tests = BTreeSet::new();
    for path in &wt.changed {
        if same.contains(path)
            || syntax(path).is_none()
            || !config.needs_proof(path)
            || config.checks.iter().any(|c| c.generated(path))
        {
            continue;
        }
        let file = wt.git.root.join(path);
        // What a link leads to is a file of its own.
        if file.is_symlink() {
            continue;
        }
        // None for a file that is gone.
        let text = std::fs::read(file).unwrap_or_default();
        let text = String::from_utf8_lossy(&text).into_owned();
        for_tests.append(&mut test_modules(path, &text));
        let found = read(path, &text);
        if !found.is_empty() {
            now.insert(path, (found, text));
        }
    }
    if now.is_empty() {
        return Ok(Vec::new());
    }
    let renamed = wt.git.renamed(&wt.base)?;
    let mut left = Vec::new();
    let mut before = Vec::new();
    // A file that only moved took all it silenced along.
    let mut compared: BTreeSet<&str> = renamed
        .iter()
        .filter(|(new, _)| same.contains(*new))
        .map(|(_, old)| old.as_str())
        .collect();
    for (path, (mut found, text)) in now {
        let old = renamed.get(path).map_or(path, String::as_str);
        let was = base(old)?;
        before.append(&mut kept(&mut found, read(old, &was), &was, &text));
        left.append(&mut found);
        compared.insert(old);
    }
    if left.is_empty() {
        return Ok(left);
    }
    // One that is left may have come with its code from any file that lost lines.
    for path in wt.git.lost_lines(&wt.base)? {
        if !compared.contains(path.as_str()) && syntax(&path).is_some() {
            before.append(&mut read(&path, &base(&path)?));
        }
    }
    // A module of tests may be declared where nothing changed.
    let rust = left.iter().filter(|new| new.by == "rust");
    for file in rust
        .flat_map(|new| declaring(&new.path))
        .collect::<BTreeSet<_>>()
    {
        // Most are not there.
        let text = std::fs::read(wt.git.root.join(&file)).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        for_tests.append(&mut test_modules(&file.to_string_lossy(), &text));
    }
    let in_tests = |path: &str| {
        let file = Path::new(path).with_extension("");
        beside_the_source(path) || file.ancestors().any(|module| for_tests.contains(module))
    };
    pair(&mut left, &mut before, |new, old| {
        new.taken(old, in_tests(&new.path))
    });
    for new in &mut left {
        new.test |= in_tests(&new.path);
    }
    left.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
    Ok(left)
}

/// How much `found` silences, by the levels the config gives the rules its checks read.
fn silences(config: &Config, found: &Found) -> Silences {
    if found.rule.every {
        return Silences::Every;
    }
    let Some(rule) = &found.rule.name else {
        return Silences::Every;
    };
    // Clippy's settings let tests break it, so there it silences nothing.
    if found.test && config.settings.clippy_in_tests().contains(rule) {
        return Silences::Other;
    }
    let read = |tool: &Tool| {
        let mut specs = config.checks.iter().filter_map(|c| c.findings.as_ref());
        specs.any(|f| f.tools.contains(tool))
    };
    let mut tools = found.tools.iter().filter(|t| read(t));
    if tools.any(|t| config.settings.lints().blocks(*t, rule)) {
        Silences::Blocking
    } else {
        Silences::Other
    }
}

/// Notes in `proof` what the change newly silences, and says those that need no warning; the
/// others are in what the proof does not show.
pub(crate) fn note(config: &Config, wt: &Worktree, proof: &mut Proof) -> Result<()> {
    proof.suppressions = new(config, wt)?
        .into_iter()
        .map(|found| Suppression {
            silences: silences(config, &found),
            file: found.path,
            line: found.line,
            rule: found.rule.name,
        })
        .collect();
    for line in Suppression::lines(&proof.suppressions) {
        println!("{line}");
    }
    Ok(())
}
