//! Workarounds in a project that can go. A comment names the change of Fearlezz it waits for
//! by its number, as GitHub writes one in another repository (`fearlezz` or its full name, `#`
//! and the number). The changelog this binary ships says which release has that change, so once
//! a machine runs it, `fearlezz` and a session start name the places left. Nothing is asked of
//! the network.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use regex::Regex;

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
    // Fixed text, which git finds several times faster than a pattern; what is around it is
    // read here.
    cmd.args(["grep", "-I", "-n", "-z", "-i", "-F", "--no-color"])
        .args(["--untracked", "--no-recurse-submodules"])
        .args(["-e", "fearlezz#", "--", ".", ":(exclude,icase)*.md"])
        .current_dir(root);
    // It also fails when nothing matches.
    let found = crate::process::read(&mut cmd, Some(BUDGET)).ok()?;
    // Ours alone: no longer name, and no other owner's repository.
    let change = Regex::new(r"(?i)(?:^|[^\w/-]|\bfearlezz-dev/)fearlezz#([0-9]+)").ok()?;
    let releases = released(CHANGELOG);
    let found = String::from_utf8_lossy(&found);
    let places: Vec<String> = found
        .lines()
        .filter_map(matched)
        .flat_map(|(file, at, text)| {
            let numbers = change.captures_iter(text).filter_map(|c| c.get(1));
            numbers
                .filter_map(|n| n.as_str().parse::<u64>().ok())
                .filter_map(|n| Some((n, releases.get(&n)?)))
                .map(|(n, version)| format!("{file}:{at} (fearlezz#{n}, in {version})"))
                .collect::<Vec<_>>()
        })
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

/// The file, line number and text of one line git found, apart by a NUL (the last two by a
/// colon in an older git).
fn matched(found: &str) -> Option<(&str, &str, &str)> {
    let (file, rest) = found.split_once('\0')?;
    let (at, text) = rest.split_once(['\0', ':'])?;
    Some((file, at, text))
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
