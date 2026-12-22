//! Workarounds in a project that can go. A comment names the change of Fearlezz it waits for
//! by its number, as GitHub writes one in another repository (`fearlezz` or its full name, `#`
//! and the number). The changelog this binary ships says which release has that change, so once
//! a machine runs it, `fearlezz` and a session start name the places left. Nothing is asked of
//! the network.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// Every release up to this one, newest first, as release-please writes it.
const CHANGELOG: &str = include_str!("../CHANGELOG.md");

/// How long the search of a project's files may take; without an answer nothing is said.
const BUDGET: Duration = Duration::from_secs(2);

/// How many places are named one by one.
const NAMED: usize = 3;

/// The changes and their release: the newest one, when several name the same number.
fn released(changelog: &str) -> BTreeMap<u64, &str> {
    let mut releases = BTreeMap::new();
    let mut version = None;
    for line in changelog.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            version = heading
                .strip_prefix('[')
                .and_then(|h| h.split_once(']'))
                .map(|(version, _)| version);
        }
        let (Some(version), true) = (version, line.starts_with("* ")) else {
            continue;
        };
        let numbers = line
            .split("[#")
            .skip(1)
            .filter_map(|rest| rest.split_once("](")?.0.parse().ok());
        for number in numbers {
            releases.entry(number).or_insert(version);
        }
    }
    releases
}

/// The places in the files of the project at `root` that name a change this Fearlezz has, as one
/// line to show: the first three named, the rest counted. Markdown tells of changes and works
/// around none, so it is left out.
pub(crate) fn done(root: &Path) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.args(["grep", "-I", "-n", "-o", "-z", "--no-color", "--untracked"])
        .args(["-E", "(^|[^[:alnum:]_-])fearlezz#[0-9]+"])
        .args(["--", ".", ":(exclude,icase)*.md"])
        .current_dir(root);
    // It also fails when nothing matches.
    let found = crate::process::read(&mut cmd, Some(BUDGET)).ok()?;
    let releases = released(CHANGELOG);
    let found = String::from_utf8_lossy(&found);
    let places: Vec<String> = found
        .lines()
        .filter_map(|line| place(line, &releases))
        .collect();
    let named = places.get(..NAMED).unwrap_or(&places).join(", ");
    let more = match places.len().saturating_sub(NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    (!places.is_empty()).then(|| {
        format!(
            "{named}{more}: this Fearlezz has what is named there, so a workaround for it can go \
             once CI and every machine run that version or newer; tell the developer"
        )
    })
}

/// One match of git's, its file, line and text apart by a NUL (the line's by a colon in an
/// older git), when its change is in a release.
fn place(found: &str, releases: &BTreeMap<u64, &str>) -> Option<String> {
    let (file, rest) = found.split_once('\0')?;
    let (at, text) = rest.split_once(['\0', ':'])?;
    let number: u64 = text.rsplit_once('#')?.1.parse().ok()?;
    let version = releases.get(&number)?;
    Some(format!("{file}:{at} (fearlezz#{number}, in {version})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_in_the_newest_release_that_names_it() {
        let changelog = "# Changelog\n\n* no release ([#1](u))\n\n## [0.2.0](u) (day)\n\n### Bug \
                         Fixes\n\n* two ([#3](u)) ([abc](u)), closes [#2](u)\n\n## [0.1.0](u) \
                         (day)\n\n* one ([#2](u))\n* four ([#4](u))\n";
        let releases = released(changelog);
        assert_eq!(
            releases,
            BTreeMap::from([(2, "0.2.0"), (3, "0.2.0"), (4, "0.1.0")])
        );
    }
}
