//! A step that joins commands with `&&`: whether its last one began, and whether it is what
//! reported the findings. A shell gives one exit for all of them, so an old finding that ends a
//! linter with 1 would also explain why the command after it never ran, or failed.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::config::Check;

/// The file the step leaves when its last command begins: how long each report was then.
const MARK: &str = ".last-command";

/// A step whose last joined command is marked as it begins.
pub(crate) struct Joined {
    /// The step, which also writes the mark.
    pub script: String,
    mark: PathBuf,
    /// Where the findings may be, the first that is there holding them.
    reports: Vec<PathBuf>,
}

impl Joined {
    /// `script` with its last joined command marked in `out`; None when it joins none, or in a
    /// way [`last`] does not read.
    pub(crate) fn of(script: &str, out: &Path, reports: Vec<PathBuf>) -> Option<Self> {
        let (before, after) = script.split_at_checked(last(script)?)?;
        let mark = out.join(MARK);
        let mut lengths = String::new();
        for report in &reports {
            write!(lengths, "wc -c <{} || echo 0; ", quoted(report)?).ok()?;
        }
        // It succeeds whatever happens to it, so the commands around it run as they would.
        let marks = format!(
            "{{ {{ {lengths}:; }} 2>/dev/null >|{} || :; }}",
            quoted(&mark)?
        );
        Some(Joined {
            script: format!("{before} {marks} &&{after}"),
            mark,
            reports,
        })
    }

    /// Whether the last command began and wrote to the report since, if there is one; what it
    /// added to its stdout is a report only when it `reads` as one, since any tool prints. Takes
    /// the mark away.
    pub(crate) fn last_reported(&self, reads: impl Fn(&str) -> bool) -> bool {
        let Ok(marked) = std::fs::metadata(&self.mark).and_then(|m| m.modified()) else {
            return false;
        };
        let lengths = std::fs::read_to_string(&self.mark).unwrap_or_default();
        // A mark that stays only leaves a small file beside the run's proof.
        drop(std::fs::remove_file(&self.mark));
        let written = |path: &PathBuf| -> Option<(SystemTime, u64)> {
            let file = path.metadata().ok()?;
            Some((file.modified().ok()?, file.len()))
        };
        let mut lengths = lengths.lines().map(|line| line.trim().parse::<u64>().ok());
        for report in &self.reports {
            let before = lengths.next().flatten();
            if let Some((at, length)) = written(report) {
                if report.ends_with(crate::read::STDOUT) {
                    return since(report, before.unwrap_or_default()).is_none_or(|new| reads(&new));
                }
                return at > marked || Some(length) != before;
            }
        }
        true
    }
}

/// Whether a pass of `check` whose command ended with `exit` may be one its findings alone
/// explained, though its last joined command never ran or is what failed: what a Fearlezz from
/// before [`Joined`] passed.
pub(crate) fn may_hide(check: &Check, exit: Option<i32>) -> bool {
    exit.is_some_and(|code| code != 0)
        && check.findings.is_some()
        && check
            .command
            .steps
            .last()
            .is_some_and(|step| last(step).is_some())
}

/// Whether the last joined command of `check` is only found since an `|| exit 1` after it is read,
/// which the first of [`crate::read::READERS`] to do so tells apart.
pub(crate) fn exits_after(check: &Check) -> bool {
    check.command.steps.last().is_some_and(|step| {
        let now = last(step);
        now.is_some() && now != last_joined(step, false)
    })
}

/// What was written to `path` after its first `length` bytes; None when nobody can read it.
fn since(path: &Path, length: u64) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    let new = bytes.get(usize::try_from(length).ok()?..)?;
    Some(String::from_utf8_lossy(new).into_owned())
}

/// `path` as one word of a shell.
fn quoted(path: &Path) -> Option<String> {
    Some(format!("'{}'", path.to_str()?.replace('\'', r"'\''")))
}

/// A list of joined commands, as far as it is read.
struct List {
    before: Vec<Joint>,
    /// The command being read.
    now: Joint,
    /// It ended; the next command begins another.
    over: bool,
    /// The bracket that opened it.
    open: u8,
}

/// One command of a list, with what `||` and `|` join to it.
struct Joint {
    /// Where it begins, just after its `&&`; None for the first.
    at: Option<usize>,
    /// Where the last command begins of the group it is, `(...)` or `{ ...; }`.
    inner: Option<usize>,
    /// It only prints, changes the folder or forgets a variable, so nobody misses it when it does
    /// not run.
    prints: bool,
    /// Which command began last says little: another stands in when this one fails (`||`), or it
    /// ends the script with an exit that may be an earlier command's.
    unclear: bool,
    empty: bool,
}

impl Joint {
    fn new(at: Option<usize>) -> Self {
        Joint {
            at,
            inner: None,
            prints: false,
            unclear: false,
            empty: true,
        }
    }

    /// Reads `word` of it, its `first` one naming what it runs.
    fn word(&mut self, word: &str, first: bool) {
        if first {
            // After `||` or `|` it is not all there is.
            self.prints = self.empty
                && self.inner.is_none()
                && !self.unclear
                && matches!(
                    word,
                    "echo" | "printf" | "true" | ":" | "cd" | "pushd" | "popd" | "unset"
                );
            self.unclear |= matches!(word, "exit" | "return");
        }
        // What it runs to know what to print may fail or be missed.
        self.prints &= !word.contains("$(") && !word.contains('`');
        self.empty = false;
    }
}

impl List {
    fn new(open: u8) -> Self {
        List {
            before: Vec::new(),
            now: Joint::new(None),
            over: false,
            open,
        }
    }

    /// Its command being read, a new list's first one when the list before it ended.
    fn command(&mut self) -> &mut Joint {
        if std::mem::take(&mut self.over) {
            self.before.clear();
            self.now = Joint::new(None);
        }
        &mut self.now
    }

    /// Joins the command that begins at `at` to it.
    fn join(&mut self, at: usize) {
        let done = std::mem::replace(self.command(), Joint::new(Some(at)));
        self.before.push(done);
    }

    /// A `;`, `&` or line end; after `&&`, `||` or `|` a line end joins the next line to it.
    fn end(&mut self) {
        self.over |= !self.now.empty;
    }

    fn last(&self) -> Option<usize> {
        let mut commands = std::iter::once(&self.now).chain(self.before.iter().rev());
        let command = commands.find(|c| !c.prints)?;
        if command.unclear {
            return None;
        }
        command.inner.or(command.at)
    }
}

/// Where the last command begins that `&&` joins to others at the end of `script`, whose exit
/// is the script's when it runs: the place just after its `&&`. None when there is none, and
/// for what this does not read: here documents, `[[ ]]`, `(( ))`, `$'...'`, functions, `case`,
/// commands joined inside `if`, `for` or `while`, or with one, and what the mark would change: a
/// script that reads `$_` or `PIPESTATUS`. A plain `|| exit 1` after a command only hands its
/// failure on, so it reads as if it was not there.
fn last(script: &str) -> Option<usize> {
    last_joined(script, true)
}

/// As [`last`]; an `|| exit 1` is a command that stands in, as any other, unless it `reads_exits`.
fn last_joined(script: &str, reads_exits: bool) -> Option<usize> {
    if reads_the_command_before(script) {
        return None;
    }
    let text = script.as_bytes();
    let mut lists = vec![List::new(0)];
    // Whether the next word names a command.
    let mut first = true;
    let mut i = 0;
    while let Some(&c) = text.get(i) {
        let next = text.get(i + 1).copied();
        let list = lists.last_mut()?;
        match c {
            b' ' | b'\t' | b'\r' => i += 1,
            b'\\' if next == Some(b'\n') => i += 2,
            b'#' => {
                while text.get(i).is_some_and(|c| *c != b'\n') {
                    i += 1;
                }
            }
            b'&' if next == Some(b'&') => {
                i += 2;
                list.join(i);
                first = true;
            }
            b'&' if next == Some(b'>') => {
                list.command().prints = false;
                i += 2;
            }
            b'\n' | b';' | b'&' => {
                list.end();
                first = true;
                i += 1;
            }
            b'|' if reads_exits && next == Some(b'|') && failing_exit(script, i + 2).is_some() => {
                i = failing_exit(script, i + 2)?;
            }
            b'|' => {
                let command = list.command();
                command.unclear |= next == Some(b'|');
                command.inner = None;
                command.prints = false;
                command.empty = true;
                first = true;
                i += if matches!(next, Some(b'|' | b'&')) {
                    2
                } else {
                    1
                };
            }
            b'(' => {
                if !first || next == Some(b'(') {
                    return None;
                }
                list.command().empty = false;
                lists.push(List::new(b'('));
                i += 1;
            }
            b')' => {
                close(&mut lists, b'(')?;
                first = false;
                i += 1;
            }
            // To another stream, as in `>&2`, which writes no file.
            b'>' if next == Some(b'&') => i = word(text, i + 2)?,
            b'<' | b'>' => {
                if next == Some(b'(') || (c == b'<' && next == Some(b'<')) {
                    return None;
                }
                let command = list.command();
                command.prints = false;
                command.empty = false;
                i += if matches!(next, Some(b'&' | b'>' | b'|')) {
                    2
                } else {
                    1
                };
            }
            _ => {
                let end = word(text, i)?;
                let read = script.get(i..end)?;
                i = end;
                match read {
                    "[[" => return None,
                    "{" if first => {
                        list.command().empty = false;
                        lists.push(List::new(b'{'));
                        continue;
                    }
                    "}" if first => close(&mut lists, b'{')?,
                    _ => list.command().word(read, first),
                }
                first = false;
            }
        }
    }
    let [list] = lists.as_slice() else {
        return None;
    };
    list.last()
}

/// Where the command at `i`, just after an `||`, ends when it is a plain `exit` that hands the
/// failure before it on: with no code, `$?` or one from 1 to 255, and nothing joined to it but by
/// `&&`, which never runs after it.
fn failing_exit(script: &str, i: usize) -> Option<usize> {
    let text = script.as_bytes();
    let start = blank(text, i, true);
    let end = word(text, start)?;
    if script.get(start..end)? != "exit" {
        return None;
    }
    let start = blank(text, end, false);
    let code_end = word(text, start)?;
    let code = script.get(start..code_end)?;
    let fails = matches!(code, "" | "$?" | "\"$?\"") || code.parse::<u8>().is_ok_and(|c| c != 0);
    let after = text.get(blank(text, code_end, false)..)?;
    let ends =
        matches!(after.first(), None | Some(b'\n' | b';' | b')')) || after.starts_with(b"&&");
    (fails && ends).then_some(code_end)
}

/// Where what is no command ends from `i` on: blanks, comments and, over `lines`, line ends.
fn blank(text: &[u8], mut i: usize, lines: bool) -> usize {
    while let Some(c) = text.get(i) {
        i += match c {
            b' ' | b'\t' | b'\r' => 1,
            b'\n' if lines => 1,
            b'\\' if text.get(i + 1) == Some(&b'\n') => 2,
            b'#' => text.iter().skip(i).take_while(|c| **c != b'\n').count(),
            _ => break,
        };
    }
    i
}

/// Whether `script` reads what the shell keeps of the command just before: `$_`, `PIPESTATUS`.
fn reads_the_command_before(script: &str) -> bool {
    script.contains("PIPESTATUS")
        || script.split('$').skip(1).any(|rest| {
            let name = rest.strip_prefix('{').unwrap_or(rest);
            name.strip_prefix('_').is_some_and(|rest| {
                !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            })
        })
}

/// Ends the group `open` began, a command of the list around it.
fn close(lists: &mut Vec<List>, open: u8) -> Option<()> {
    let group = lists.pop_if(|list| list.open == open)?;
    lists.last_mut()?.command().inner = group.last();
    Some(())
}

/// Where the word at `i` ends.
fn word(text: &[u8], mut i: usize) -> Option<usize> {
    while let Some(c) = text.get(i) {
        i = match c {
            b' ' | b'\t' | b'\r' | b'\n' | b';' | b'&' | b'|' | b'<' | b'>' | b'(' | b')' => break,
            _ => piece(text, i)?,
        };
    }
    Some(i)
}

/// Where the piece of a word at `i` ends: something quoted, a substitution or one byte.
fn piece(text: &[u8], i: usize) -> Option<usize> {
    match text.get(i)? {
        b'\\' => text.get(i + 1).map(|_| i + 2),
        b'\'' => Some(i + 2 + text.get(i + 1..)?.iter().position(|c| *c == b'\'')?),
        b'"' => {
            let mut i = i + 1;
            loop {
                i = match text.get(i)? {
                    b'"' => return Some(i + 1),
                    b'\'' => i + 1,
                    _ => piece(text, i)?,
                };
            }
        }
        b'`' => {
            let mut i = i + 1;
            loop {
                i += match text.get(i)? {
                    b'`' => return Some(i + 1),
                    b'\\' => 2,
                    _ => 1,
                };
            }
        }
        b'$' => match text.get(i + 1) {
            Some(b'(') => within(text, i + 2, b')'),
            // Bash runs what follows a blank or `|` here, as in `$(`.
            Some(b'{') if matches!(text.get(i + 2), Some(b' ' | b'\t' | b'\n' | b'|')) => None,
            Some(b'{') => within(text, i + 2, b'}'),
            // Bash's own: `$'...'`, and `$[...]` for arithmetic.
            Some(b'\'' | b'[') => None,
            _ => Some(i + 1),
        },
        _ => Some(i + 1),
    }
}

/// Where the substitution whose inside begins at `i` ends, at its `close`. None for one that
/// may hold a bracket or quote that is not what it looks like.
fn within(text: &[u8], mut i: usize, close: u8) -> Option<usize> {
    loop {
        i = match text.get(i)? {
            c if *c == close => return Some(i + 1),
            b'(' if close == b')' => within(text, i + 1, b')')?,
            b'#' if close == b')' => return None,
            // Its patterns end with a `)` of their own.
            b'c' if close == b')' && names_case(text, i) => return None,
            b'<' if text.get(i + 1) == Some(&b'<') => return None,
            b'\'' | b'"' if close == b'}' => return None,
            _ => piece(text, i)?,
        };
    }
}

/// Whether the word `case` stands at `i`.
fn names_case(text: &[u8], i: usize) -> bool {
    let ends = |c: Option<&u8>| c.is_none_or(|c| !c.is_ascii_alphanumeric() && *c != b'_');
    text.get(i..).is_some_and(|rest| rest.starts_with(b"case"))
        && ends(text.get(i + 4))
        && ends(i.checked_sub(1).and_then(|i| text.get(i)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_joined_command_is_found_where_the_script_ends_with_it() {
        // Each `@` is where it begins.
        for marked in [
            "a &&@ b",
            "a&&@b",
            "a && b &&@ c d",
            "a &&@\n  # then && not\n  b\n",
            "a; b &&@ c;",
            "a\nb &&@ c # && d\n",
            "a || b &&@ c",
            "a &&@ b | c",
            "a &&@ b >f 2>&1",
            "a & b &&@ c",
            "(a &&@ b)",
            "a && (b &&@ c) >f",
            "a && { b &&@ c; }",
            "a &&@ (b; c)",
            "{ a; } &&@ b",
            "if a && b; then c; fi\nd &&@ e",
            "a \"x && $(b \"y && z\") '\" &&@ c",
            "a 'x && y' \\&\\& &&@ c",
            "a ${x:-y} $((1 + 2)) `b && c` &&@ d",
            "a &&@ b && echo ok",
            "a &&@ b && printf '%s' ok && true",
            "a &&@ echo \"$(b)\"",
            "a &&@ echo b | c",
            "a &&@ echo b >f",
            "a &&@ b && echo ok >&2",
            "a &&@ b && >&2 echo ok",
            "a &&@ b $_x",
            "a &&@ b && cd ..",
            "(a &&@ b && popd && unset X)",
            "a &&@ cd \"$(b)\"",
            "a && cd b &&@ c",
            "a \"$(b lowercase c)\" &&@ d",
            "a é &&@ ü",
            "a &&@ b || exit 1",
            "a &&@ b||exit",
            "a &&@ b || exit $?;",
            "a &&@ b || exit \"$?\" # or else",
            "a &&@ b || # or else\n\n  exit \\\n 255\n",
            "a &&@ b && echo ok || exit 1",
            "a &&@ b || exit 1 && echo ok",
            "a || exit 1 &&@ b",
            "a &&@ b | c || exit 1",
            "(a &&@ b || exit 1)",
            "(a &&@ b) || exit 1",
            "a && { b &&@ c; } || exit 1",
            "a && { b &&@ c || exit 1; }",
            "cd a || exit 1; b &&@ c || exit 1",
            "a 'b || exit 1' &&@ c || exit 1",
        ] {
            let script = marked.replace('@', "");
            assert_eq!(last(&script), marked.find('@'), "{marked}");
        }
    }

    #[test]
    fn a_script_that_joins_nothing_at_its_end_or_is_not_read_has_none() {
        for script in [
            "",
            "a",
            "a && b; c",
            "a && b\nc",
            "a && echo ok",
            "a && b || c",
            "a && echo ok 1>&2",
            "a && cd ..",
            "a && b \"${ { c; }; echo \"p && q\"; }\"",
            "a && b $[1 && 0]",
            "a && b \"$(case $X in x) echo \"p && q\";; esac)\"",
            "a && b $(\ncase $X in x) c;; esac) && d",
            "a; c=$?; b && exit $c",
            "a && b \"$_\"",
            "a && b ${_}",
            "a | b && test ${PIPESTATUS[0]} = 0",
            "a && if b; then c; fi",
            "a 'b && c'",
            "a # && b",
            "[[ a && b ]]",
            "! [[ a && b ]]",
            "((a && b))",
            "a $((1 && 2))",
            "cat <<E\na && b\nE",
            "if a; then b && c; fi",
            "f() { a && b; }",
            "case a in a) b && c ;; esac",
            "a 'b && c",
            "a && b)",
            "(a && b",
            "a $'\\'' && b",
            "a || exit 1",
            "a && echo ok || exit 1",
            "a && b || exit 0",
            "a && b || exit 256",
            "a && b || exit $c",
            "a && b || exit 1 2>f",
            "a && b || exit 1 >f",
            "a && b || exit 1 | c",
            "a && b || exit 1 || c",
            "a && b || exit 1 &",
            "a && b || exit 1 2",
            "a && b || exits",
            "a && b || 'exit' 1",
            "a && b || c || exit 1",
            "a && b || (exit 1)",
            "a && b || { c; exit 1; }",
            "a && b || exit 1; c",
            "a && b || exit 1\nc",
            "a; c=$?; b && exit $c || exit 1",
            "if a && b || exit 1; then c; fi",
        ] {
            assert_eq!(last(script), None, "{script}");
        }
    }
}
