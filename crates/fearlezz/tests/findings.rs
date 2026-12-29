//! Findings: a check reports problems at file and line; only the lines a change touched count.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::{Repo, edit_stored, executable};

/// A linter that flags every line containing TODO (gate) or XXX (flag), anywhere in src.
const CONFIG: &str = r#"
[check.lint]
run = '''
grep -n -H -e TODO -e XXX src/*.txt | while IFS=: read -r file line text; do
  case "$text" in
    *TODO*) level=gate ;;
    *) level=flag ;;
  esac
  printf '{"file":"%s","line":%s,"level":"%s","rule":"no-markers","message":"marker left in","fix":"finish it or open an issue"}\n' "$file" "$line" "$level"
done > "$FEARLEZZ_OUT/findings.jsonl"
'''
stage = "working"
inputs = ["src/**"]
findings = "jsonl"
"#;

const OLD: &str = "one\nTODO from long ago\nthree\nfour\n";

fn feature() -> Repo {
    let repo = Repo::new(CONFIG, &[("src/a.txt", OLD)]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo
}

#[test]
fn reading_findings_another_way_runs_the_check_again() {
    let repo = feature();
    repo.write("src/a.txt", &format!("{OLD}five\n"));
    let first = repo.fz(&["run", "lint"]);
    assert!(first.ok, "{}\n{}", first.stdout, first.stderr);
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write(
        "fearlezz.toml",
        &config.replace("findings = \"jsonl\"", "findings = \"sarif\""),
    );
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.stdout.contains("1 reused"), "{}", out.stdout);
}

/// Leaves a result as a Fearlezz stored it that passed a report it could not read.
fn by_an_older_fearlezz(result: &mut serde_json::Value) {
    let result = result.as_object_mut().unwrap();
    result.insert("outcome".into(), "passed".into());
    result.remove("why");
    result.remove("reports_read");
}

/// Its inputs are the same, so what a person said of its pictures holds, but its pass may stand
/// on a report nobody read.
#[test]
fn a_stored_pass_from_an_older_fearlezz_runs_once_more_and_is_not_called_unstable() {
    let repo = feature();
    repo.write("src/a.txt", &format!("{OLD}five\n"));
    assert!(repo.fz(&["run", "lint"]).ok);
    let again = repo.fz(&["run", "lint"]);
    assert!(again.stdout.contains("1 reused"), "{}", again.stdout);
    edit_stored(&repo, by_an_older_fearlezz);
    let stands = repo.fz(&["--plan"]);
    assert!(
        stands.stdout.contains("needs a fresh run"),
        "{}",
        stands.stdout
    );
    let out = repo.fz(&["run", "lint"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(!out.stdout.contains("1 reused"), "{}", out.stdout);
    let again = repo.fz(&["run", "lint"]);
    assert!(again.stdout.contains("1 reused"), "{}", again.stdout);
}

#[test]
fn a_report_that_fails_now_and_passed_unread_before_is_not_called_unstable() {
    let repo = Repo::new(
        "[check.lint]\nrun = \"echo '{' > $FEARLEZZ_OUT/findings.jsonl\"\nstage = \"working\"\nfindings = \"jsonl\"\n",
        &[("src/a.txt", OLD)],
    );
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/a.txt", "one\n");
    assert!(!repo.fz(&["run", "lint"]).ok);
    edit_stored(&repo, by_an_older_fearlezz);
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains("unstable"), "{}", out.stdout);
    let plan = repo.fz(&["--plan"]);
    assert!(!plan.stdout.contains("unstable"), "{}", plan.stdout);
}

/// What was asked of the work is not shown, nor waiting for a look, by a pass that may stand on
/// a report nobody read.
#[test]
fn a_stored_pass_from_an_older_fearlezz_shows_nothing_of_what_was_asked() {
    let repo = Repo::new(
        "[check.page]\nrun = \"cp src/a.txt $FEARLEZZ_OUT/home.txt\"\nstage = \"working\"\ntexts = \"*.txt\"\nfindings = \"jsonl\"\n",
        &[("src/a.txt", OLD)],
    );
    repo.branch("feat/x");
    let ok = |args: &[&str]| {
        let out = repo.fz(args);
        assert!(out.ok, "{args:?}: {}\n{}", out.stdout, out.stderr);
        out.stdout
    };
    ok(&["say", "asked", "A new home", "It shows one"]);
    ok(&["say", "part", "1", "--by", "page: home"]);
    repo.write("src/a.txt", "one\n");
    let waits = "1. It shows one: waits for your look";
    ok(&["run", "page"]);
    let asked = ok(&["--asked"]);
    assert!(asked.contains(waits), "{asked}");
    edit_stored(&repo, by_an_older_fearlezz);
    let asked = ok(&["--asked"]);
    assert!(
        asked.contains("1. It shows one: nothing shows this"),
        "{asked}"
    );
    ok(&["run", "page"]);
    let asked = ok(&["--asked"]);
    assert!(asked.contains(waits), "{asked}");
}

/// The run on the base commit is a stored result too, and a check can have both.
#[test]
fn a_check_with_texts_and_findings_runs_once_more_here_and_on_the_base() {
    let repo = Repo::new(
        "[check.page]\nrun = [\"cp src/a.txt $FEARLEZZ_OUT/home.txt\", \"sh count.sh\"]\nstage = \"working\"\ntexts = \"*.txt\"\nfindings = \"jsonl\"\nenv = [\"RAN\"]\n",
        &[("src/a.txt", OLD), ("count.sh", "echo ran >> \"$RAN\"\n")],
    );
    let ran = tempfile::NamedTempFile::new().unwrap();
    let env = [("RAN", ran.path().to_str().unwrap())];
    let times = || std::fs::read_to_string(ran.path()).unwrap().lines().count();
    repo.branch("feat/x");
    repo.write("src/a.txt", "one\n");
    let changed = |out: &common::Output| {
        assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
        assert!(
            out.stdout.contains("look page: 1 changed"),
            "{}",
            out.stdout
        );
    };
    changed(&repo.fz_env(&["run", "page"], &env));
    assert_eq!(times(), 2);
    edit_stored(&repo, by_an_older_fearlezz);
    changed(&repo.fz_env(&["run", "page"], &env));
    assert_eq!(times(), 4);
    let again = repo.fz_env(&["run", "page"], &env);
    assert!(again.stdout.contains("1 reused"), "{}", again.stdout);
    assert_eq!(times(), 4);
}

#[test]
fn findings_on_stdout_come_from_the_last_step_alone() {
    let config = r#"
[check.lint]
run = ["echo preparing", 'printf "{\"runs\":[{\"results\":[{\"ruleId\":\"r\",\"level\":\"error\",\"message\":{\"text\":\"bad\"},\"locations\":[{\"physicalLocation\":{\"artifactLocation\":{\"uri\":\"src/a.txt\"},\"region\":{\"startLine\":2}}}]}]}]}"']
stage = "working"
findings = "sarif"
"#;
    let repo = Repo::new(config, &[("src/a.txt", "one\n")]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/a.txt", "one\ntwo\n");
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("gate src/a.txt:2  r  bad"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("SARIF:"), "{}", out.stdout);
}

#[test]
fn old_findings_do_not_block_new_work() {
    let repo = feature();
    repo.write("src/a.txt", &format!("{OLD}five\n"));
    let out = repo.fz(&["run", "lint"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("(1 more on lines this change did not touch)"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_gate_on_a_changed_line_fails_and_says_where() {
    let repo = feature();
    repo.write("src/a.txt", &format!("{OLD}TODO new one\n"));
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok);
    assert!(
        out.stdout.contains("fail lint: blocking findings"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout
            .contains("gate src/a.txt:5  no-markers  marker left in"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("fix: finish it or open an issue"));
    let status = repo.fz(&[]);
    assert!(
        status.stdout.contains("findings lint:"),
        "{}",
        status.stdout
    );
}

#[test]
fn a_flag_passes_but_is_shown() {
    let repo = feature();
    repo.write("src/a.txt", &format!("{OLD}XXX look again\n"));
    let out = repo.fz(&["run", "lint"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("flag src/a.txt:5  no-markers"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_new_file_counts_as_changed_everywhere() {
    let repo = feature();
    repo.write("src/b.txt", "fine\nTODO in a new file\n");
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("gate src/b.txt:2"), "{}", out.stdout);
}

#[test]
fn everywhere_counts_old_findings_too() {
    let config = CONFIG.replace(
        "findings = \"jsonl\"",
        "findings = { read = \"jsonl\", on = \"everywhere\" }",
    );
    let repo = Repo::new(&config, &[("src/a.txt", OLD)]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/a.txt", &format!("{OLD}five\n"));
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("gate src/a.txt:2"), "{}", out.stdout);
}

#[test]
fn the_same_files_with_other_changed_lines_are_judged_again() {
    // main gains the TODO in a later commit; one branch starts after it, one before.
    let repo = Repo::new(CONFIG, &[("src/a.txt", "one\ntwo\nthree\nfour\n")]);
    let before = repo.git(&["rev-parse", "HEAD"]).trim().to_string();
    repo.write("src/a.txt", OLD);
    repo.commit("old todo");
    let same = format!("{OLD}five\n");

    repo.branch("feat/after");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/a.txt", &same);
    assert!(repo.fz(&["run", "lint"]).ok);
    repo.commit("five");

    // Identical file, but on this branch the TODO line is new: no reuse of the pass above.
    repo.git(&["switch", "-q", "-c", "feat/before", &before]);
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/a.txt", &same);
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("gate src/a.txt:2"), "{}", out.stdout);
}

#[test]
fn a_tool_that_crashes_without_findings_fails() {
    let config = CONFIG.replace("grep -n", "exit 3; grep -n");
    let repo = Repo::new(&config, &[("src/a.txt", OLD)]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/a.txt", &format!("{OLD}five\n"));
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok);
    assert!(out.stdout.contains("fail lint (exit 3)"), "{}", out.stdout);
}

#[test]
fn a_ci_checkout_with_only_the_remote_base_still_judges_the_change() {
    let repo = feature();
    // A pull request checkout: the base exists only as origin/main.
    repo.git(&["update-ref", "refs/remotes/origin/main", "main"]);
    repo.git(&["branch", "-D", "main"]);
    repo.write("src/a.txt", &format!("{OLD}TODO new one\n"));
    repo.commit("new marker");
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("gate src/a.txt:5"), "{}", out.stdout);
}

#[test]
fn a_missing_base_is_an_error_not_an_empty_change() {
    let repo = feature();
    repo.git(&["branch", "-D", "main"]);
    let out = repo.fz(&[]);
    assert!(!out.ok);
    assert!(
        out.stderr.contains("the base branch main is not here"),
        "{}",
        out.stderr
    );
}

#[test]
fn the_developers_diff_settings_do_not_hide_changed_lines() {
    let repo = feature();
    repo.git(&["config", "diff.noprefix", "true"]);
    repo.write("src/a.txt", &format!("{OLD}TODO new one\n"));
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("gate src/a.txt:5"), "{}", out.stdout);
}

#[test]
fn a_finding_named_from_another_folder_blocks_instead_of_hiding() {
    // The linter runs inside src/ and names files from there.
    let config = CONFIG
        .replace("grep -n -H", "cd src && grep -n -H")
        .replace("src/*.txt", "*.txt");
    let repo = Repo::new(&config, &[("src/a.txt", OLD)]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/a.txt", &format!("{OLD}XXX new\n"));
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("findings name a.txt, which are not files from the repository root"),
        "{}",
        out.stdout
    );
}

/// A scanner that reports SARIF with no level and no line: one result on `a.lock`, as a
/// dependency scanner reports a lockfile.
fn scanner(findings: &str) -> String {
    format!(
        r#"
[check.scan]
run = '''
printf '{{"runs":[{{"results":[{{"ruleId":"CVE-1","message":{{"text":"a.lock is vulnerable"}},"locations":[{{"physicalLocation":{{"artifactLocation":{{"uri":"a.lock"}}}}}}]}}]}}]}}'
'''
stage = "working"
inputs = ["*.lock"]
findings = {findings}
"#
    )
}

#[test]
fn a_check_can_set_the_level_and_fix_of_findings_the_tool_gave_none() {
    let repo = Repo::new(
        &scanner(r#"{ read = "sarif", level = "gate", fix = "upgrade it" }"#),
        &[("a.lock", "1\n")],
    );
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("a.lock", "2\n");
    let out = repo.fz(&["run", "scan"]);
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("gate a.lock  CVE-1  a.lock is vulnerable"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("fix: upgrade it"), "{}", out.stdout);
}

#[test]
fn a_finding_without_a_line_counts_when_the_change_touched_its_file() {
    let repo = Repo::new(
        &scanner(r#"{ read = "sarif", level = "flag" }"#),
        &[("a.lock", "1\n"), ("b.lock", "1\n")],
    );
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);

    // The change touched b.lock alone, so a.lock's finding is not this change's.
    repo.write("b.lock", "2\n");
    let out = repo.fz(&["run", "scan"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("(1 more on lines this change did not touch)"),
        "{}",
        out.stdout
    );

    repo.write("a.lock", "2\n");
    let out = repo.fz(&["run", "scan"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(out.stdout.contains("flag a.lock  CVE-1"), "{}", out.stdout);
}

/// A linter that ends with 1 and leaves one SARIF result of the rule `r` in a run that also holds
/// `run`, read by a check with `findings`. The change adds line 5 to src/a.txt.
fn sarif(findings: &str, result: &str, run: &str) -> Repo {
    let report = format!(
        r#"{{"runs":[{{{run}"results":[{{"ruleId":"r","message":{{"text":"bad"}},{result}}}]}}]}}"#
    );
    let config = format!(
        "[check.lint]\nrun = '''cat report.txt; exit 1'''\nstage = \"working\"\nfindings = {findings}\n\n[lints.ruff]\nr = \"flag\"\n\n[lints.eslint]\nr = \"gate\"\n\n[lints.golangci]\nr = \"off\"\n"
    );
    let files = [
        ("src/a.txt", OLD),
        ("src/old.txt", "one\n"),
        ("report.txt", &report),
    ];
    let repo = Repo::new(&config, &files);
    // A base folder the report names is this checkout.
    let root = repo.path("").to_string_lossy().into_owned();
    if report.contains("ROOT") {
        repo.write("report.txt", &report.replace("ROOT", &root));
        repo.commit("the report");
    }
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/a.txt", &format!("{OLD}five\n"));
    repo
}

const SARIF: &str = r#"{ read = "sarif" }"#;

/// A result that names no file is on no line, so nothing says it was there before the change. One
/// that blocks counts wherever the change is, by the level the check and the lint tables give it.
#[test]
fn a_sarif_result_that_blocks_and_names_no_file_fails_the_check() {
    let everywhere = r#"{ read = "sarif", on = "everywhere" }"#;
    let gate = r#"{ read = "sarif", level = "gate" }"#;
    let flag = r#"{ read = "sarif", level = "flag" }"#;
    let raised = r#"{ read = "sarif", lints = ["eslint"] }"#;
    let lowered = r#"{ read = "sarif", lints = ["ruff"] }"#;
    let off = r#"{ read = "sarif", lints = ["golangci"] }"#;
    let error = r#""level":"error""#;
    let warning = r#""level":"warning""#;
    let logical = r#""level":"error","locations":[{"logicalLocations":[{"name":"app"}]}]"#;
    for (findings, result, blocks) in [
        (SARIF, error, true),
        (SARIF, r#""level":"error","locations":[]"#, true),
        (SARIF, logical, true),
        // Not a list, so it names no file either.
        (SARIF, r#""level":"error","locations":"x""#, true),
        (gate, warning, true),
        (raised, warning, true),
        (everywhere, error, true),
        (SARIF, warning, false),
        (SARIF, r#""level":"note""#, false),
        (flag, error, false),
        (lowered, error, false),
        (everywhere, warning, false),
    ] {
        let out = sarif(findings, result, "").fz(&["run", "lint"]);
        assert_eq!(out.ok, !blocks, "{findings} {result}\n{}", out.stdout);
        let said = out.stdout.contains("gate (no file)  r  bad");
        assert_eq!(said, blocks, "{findings} {result}\n{}", out.stdout);
    }
    // A rule that is off is not there, so nothing explains the exit.
    let out = sarif(off, error, "").fz(&["run", "lint"]);
    assert!(!out.stdout.contains("(no file)"), "{}", out.stdout);
    assert!(out.stdout.contains("exit 1"), "{}", out.stdout);
}

/// A SARIF location that names `file` at `line`.
fn at(file: &str, line: u32) -> String {
    format!(
        r#"{{"physicalLocation":{{"artifactLocation":{{{file}}},"region":{{"startLine":{line}}}}}}}"#
    )
}

/// What a run says of its base folders (`FILE` is a file, which no base may be) and its files.
const FILES: &str = r#""originalUriBaseIds":{"SRC":{"uri":"file://ROOT/src/"},"FILE":{"uri":"file://ROOT/src/a.txt"},"TOP":{"uri":"file://ROOT/"},"HOME":{"uri":"file:///elsewhere/"}},"artifacts":[{"location":{"uri":"src/a.txt"}},{"location":{"uri":"src/old.txt"}},{"location":{"uri":"a.txt","uriBaseId":"SRC"}},{"location":{"uri":"src/gone.txt"}},{"description":{"text":"no location"}}],"#;

/// The place of a result is its first location that names a file: itself, or by its index in the
/// run's list of files, from the base folder it names.
#[test]
fn a_sarif_result_is_judged_at_the_first_file_it_names() {
    let (changed, old) = (r#""uri":"src/a.txt""#, r#""uri":"src/old.txt""#);
    let (gone, outside) = (
        r#""uri":"src/gone.txt""#,
        r#""uri":"file:///elsewhere/x.h""#,
    );
    let logical = r#"{"logicalLocations":[{"name":"app"}]}"#.to_string();
    let index = |n: i32| format!(r#""index":{n}"#);
    let home = r#""uri":"","uriBaseId":"HOME""#;
    let line = Some("src/a.txt:5");
    let none = Some("(no file)");
    for (locations, blocks) in [
        (vec![at(&index(0), 5)], line),
        (vec![at(&index(0), 1)], None),
        (vec![at(&index(1), 1)], None),
        (vec![at(&index(2), 5)], line),
        (vec![at(&index(2), 1)], None),
        // Its own name goes before its index, as a tool that always writes 0 needs.
        (vec![at(&format!("{old},{}", index(0)), 5)], None),
        (vec![at(&format!("{changed},{}", index(1)), 5)], line),
        (vec![at(&format!(r#""uri":"",{}"#, index(0)), 5)], line),
        // A later location counts with its own line, and only after one that names no file.
        (vec![logical.clone(), at(changed, 5)], line),
        (vec![logical.clone(), at(changed, 1)], None),
        (vec![logical.clone(), at(&index(2), 5)], line),
        (vec![at(&index(4), 1), at(changed, 5)], line),
        (vec![at(old, 1), at(changed, 5)], None),
        (vec![at(outside, 5), at(changed, 5)], None),
        // A file that is not there is no place to judge.
        (vec![at(&index(3), 1), at(changed, 5)], line),
        (vec![logical.clone(), at(gone, 1), at(changed, 1)], None),
        (vec![logical.clone(), at(gone, 1)], none),
        // A base folder outside the checkout alone is no file.
        (vec![at(home, 5)], none),
        (vec![at(home, 5), at(changed, 5)], line),
        (vec![at(home, 5), at(changed, 1)], None),
        (vec![at(&format!("{home},{}", index(0)), 5)], line),
        (vec![at(&format!("{home},{}", index(1)), 5)], None),
        // An index that says nothing.
        (vec![at(&index(-1), 5)], none),
        (vec![at(&index(4), 5)], none),
        (vec![at(&index(9), 5)], none),
        (vec![at(r#""index":"0""#, 5)], none),
    ] {
        let result = |level: &str| {
            let locations = locations.join(",");
            format!(r#""level":"{level}","locations":[{locations}]"#)
        };
        let out = sarif(SARIF, &result("error"), FILES).fz(&["run", "lint"]);
        assert_eq!(out.ok, blocks.is_none(), "{locations:?}\n{}", out.stdout);
        let said = blocks.is_none_or(|b| out.stdout.contains(&format!("gate {b}  r  bad")));
        assert!(said, "{locations:?}\n{}", out.stdout);
        // A warning never blocks, whatever it names.
        for on in ["changed", "everywhere"] {
            let findings = format!(r#"{{ read = "sarif", on = "{on}" }}"#);
            let out = sarif(&findings, &result("warning"), FILES).fz(&["run", "lint"]);
            assert!(out.ok, "{on} {locations:?}\n{}", out.stdout);
        }
    }
    // The first location's own name that is no file here still blocks, as for any other tool, and
    // no later location or index stands in for it.
    for first in [gone.to_string(), format!("{gone},{}", index(0))] {
        let result = format!(
            r#""level":"warning","locations":[{},{}]"#,
            at(&first, 1),
            at(changed, 1)
        );
        let out = sarif(SARIF, &result, FILES).fz(&["run", "lint"]);
        assert!(!out.ok, "{first}\n{}", out.stdout);
        let said = "findings name src/gone.txt, which are not files";
        assert!(out.stdout.contains(said), "{first}\n{}", out.stdout);
    }
    // Only SARIF may leave the file out; what a jsonl finding means is for its author to say.
    let jsonl = r#"{"file":"","line":0,"level":"gate","message":"bad"}"#;
    let out = printing("jsonl", jsonl).fz(&["run", "lint"]);
    assert!(out.ok, "{}", out.stdout);
}

/// A first location that names only a base folder in this checkout always blocked, a warning too, as
/// any path that is no file here. An index or a later location never excuses that.
#[test]
fn a_sarif_result_that_names_only_a_folder_here_blocks_whatever_else_it_names() {
    let (changed, old) = (r#""uri":"src/a.txt""#, r#""uri":"src/old.txt""#);
    for folder in [
        r#""uriBaseId":"SRC""#,
        r#""uri":"","uriBaseId":"SRC""#,
        r#""uri":"","uriBaseId":"SRC","index":0"#,
        r#""uri":"","uriBaseId":"SRC","index":1"#,
        r#""uriBaseId":"SRC","index":1"#,
    ] {
        for later in [vec![], vec![at(old, 1)], vec![at(changed, 5)]] {
            for level in ["error", "warning"] {
                let mut locations = vec![at(folder, 1)];
                locations.extend(later.clone());
                let result = format!(r#""level":"{level}","locations":[{}]"#, locations.join(","));
                let out = sarif(SARIF, &result, FILES).fz(&["run", "lint"]);
                assert!(!out.ok, "{result}\n{}", out.stdout);
                let said = "findings name src, which are not files";
                assert!(out.stdout.contains(said), "{result}\n{}", out.stdout);
            }
        }
    }
}

/// The checkout's own folder is no file, and a result that names only that is told apart from one
/// that names none: it never takes the other's place, whatever level it has.
#[test]
fn a_sarif_result_without_a_file_blocks_beside_one_that_names_the_root_folder() {
    let top = at(r#""uri":"","uriBaseId":"TOP""#, 1);
    let home = at(r#""uri":"","uriBaseId":"HOME""#, 1);
    for on in ["everywhere", "changed"] {
        let raised =
            format!(r#"{{ read = "sarif", on = "{on}", level = "flag", lints = ["eslint"] }}"#);
        for first in [home.as_str(), ""] {
            let two = format!(
                r#""locations":[{first}]}},{{"ruleId":"r","message":{{"text":"top"}},"locations":[{top}]"#
            );
            let out = sarif(&raised, &two, FILES).fz(&["run", "lint"]);
            assert!(!out.ok, "{on} {first}\n{}", out.stdout);
            for said in ["gate (no file)  r  bad", "flag (no file)  findings name "] {
                assert!(out.stdout.contains(said), "{on} {first}\n{}", out.stdout);
            }
        }
    }
}

/// A base that is a file here, which SARIF does not allow, was always the place of its result, by
/// its line: an index or a later location never moves it.
#[test]
fn a_sarif_result_whose_base_is_a_file_here_stays_at_that_file() {
    let old = at(r#""uri":"src/old.txt""#, 1);
    let changed = at(r#""uri":"src/a.txt""#, 5);
    let base = r#""uri":"","uriBaseId":"FILE""#;
    for first in [base.to_string(), format!(r#"{base},"index":1"#)] {
        for later in [&old, &changed] {
            for (line, blocks) in [(5, true), (1, false)] {
                let result = format!(
                    r#""level":"error","locations":[{},{later}]"#,
                    at(&first, line)
                );
                let out = sarif(SARIF, &result, FILES).fz(&["run", "lint"]);
                assert_eq!(out.ok, !blocks, "{result}\n{}", out.stdout);
                let said = out.stdout.contains("gate src/a.txt:5  r  bad");
                assert_eq!(said, blocks, "{result}\n{}", out.stdout);
            }
        }
    }
}

/// An older Fearlezz counted a result without a file among those on other lines, and kept only how
/// many there were: a pass of SARIF that left any out runs once more, and no other does.
#[test]
fn a_stored_pass_that_may_hide_a_sarif_result_without_a_file_runs_once_more() {
    let on = |line: u32| {
        format!(
            r#""locations":[{{"physicalLocation":{{"artifactLocation":{{"uri":"src/a.txt"}},"region":{{"startLine":{line}}}}}}}]"#
        )
    };
    let before = |repo: &Repo, elsewhere: Option<usize>| {
        edit_stored(repo, |result| {
            assert_eq!(result["readers"], 6);
            result["readers"] = 5.into();
            result["outcome"] = "passed".into();
            if let Some(n) = elsewhere {
                result["findings"] = serde_json::json!([]);
                result["findings_elsewhere"] = n.into();
            }
            result.as_object_mut().unwrap().remove("why");
        });
    };

    let repo = sarif(SARIF, r#""level":"error""#, "");
    repo.fz(&["run", "lint"]);
    before(&repo, Some(1));
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("gate (no file)"), "{}", out.stdout);
    for wrong in ["1 reused", "unstable"] {
        assert!(!out.stdout.contains(wrong), "{wrong}\n{}", out.stdout);
    }

    // An old finding on a line looks the same in what was kept. It passes again, once.
    let repo = sarif(SARIF, &format!(r#""level":"error",{}"#, on(1)), "");
    assert!(repo.fz(&["run", "lint"]).ok);
    before(&repo, None);
    for reused in ["0 reused", "1 reused"] {
        let out = repo.fz(&["run", "lint"]);
        assert!(out.ok, "{}", out.stdout);
        assert!(out.stdout.contains(reused), "{reused}\n{}", out.stdout);
    }

    // A folder here is one finding of no rule, so its check's own level counts, not the one the
    // lint table gives the result's rule. That pass left nothing out, but the folder may have taken
    // others with it.
    let raised = r#"{ read = "sarif", level = "flag", lints = ["eslint"] }"#;
    let folder = at(r#""uri":"","uriBaseId":"SRC","index":0"#, 5);
    let result = format!(r#""level":"error","locations":[{folder}]"#);
    let promoted = sarif(raised, &result, FILES);
    let out = promoted.fz(&["run", "lint"]);
    assert!(out.ok, "{}", out.stdout);
    let said = "flag (no file)  findings name src, which are not files";
    assert!(out.stdout.contains(said), "{}", out.stdout);
    before(&promoted, None);
    for reused in ["0 reused", "1 reused"] {
        let out = promoted.fz(&["run", "lint"]);
        assert!(out.ok, "{}", out.stdout);
        assert!(out.stdout.contains(reused), "{reused}\n{}", out.stdout);
    }

    // The checkout's own folder took every result without a file, or named only by its index, and
    // the pass kept none of them, nor how many.
    let top = at(r#""uri":"","uriBaseId":"TOP""#, 1);
    for first in [String::new(), at(r#""index":0"#, 5)] {
        let two = format!(
            r#""locations":[{first}]}},{{"ruleId":"r","message":{{"text":"top"}},"locations":[{top}]"#
        );
        let repo = sarif(raised, &two, FILES);
        assert!(!repo.fz(&["run", "lint"]).ok, "{first}");
        edit_stored(&repo, |result| {
            let found = result["findings"].as_array_mut().unwrap();
            found.retain(|f| f["level"] == "flag");
            assert_eq!(found.len(), 1, "{first}");
            assert_eq!(result["findings_elsewhere"], 0, "{first}");
        });
        before(&repo, None);
        let out = repo.fz(&["run", "lint"]);
        assert!(!out.ok, "{first}\n{}", out.stdout);
        for wrong in ["1 reused", "unstable"] {
            assert!(!out.stdout.contains(wrong), "{wrong}\n{}", out.stdout);
        }
    }

    // One that left nothing out and lost no path hides nothing, nor does another format, whatever
    // its tool says itself.
    let shown = sarif(SARIF, &format!(r#""level":"warning",{}"#, on(5)), "");
    let everywhere = r#"{ read = "sarif", on = "everywhere" }"#;
    let all = sarif(everywhere, r#""level":"warning""#, "");
    let jsonl = printing(
        "jsonl",
        r#"{"file":"src/a.txt","line":1,"level":"gate","message":"old"}"#,
    );
    let said = printing(
        "jsonl",
        r#"{"file":"","line":0,"level":"flag","message":"findings name x","anywhere":true}"#,
    );
    for repo in [shown, all, jsonl, said] {
        assert!(repo.fz(&["run", "lint"]).ok);
        before(&repo, None);
        let out = repo.fz(&["run", "lint"]);
        assert!(out.stdout.contains("1 reused"), "{}", out.stdout);
    }
}

#[test]
fn a_finding_of_a_check_run_in_a_folder_names_the_file_there() {
    // The tool runs in sub/ and names `a.txt`; the root has an a.txt of its own, untouched.
    let config = r#"
[check.lint]
run = """printf '{"file":"a.txt","line":1,"level":"gate","rule":"r","message":"bad"}\n' > "$FEARLEZZ_OUT/findings.jsonl\""""
stage = "working"
dir = "sub"
findings = "jsonl"
"#;
    let repo = Repo::new(config, &[("a.txt", "root\n"), ("sub/a.txt", "old\n")]);
    repo.branch("feat/x");
    repo.write("sub/a.txt", "new\n");
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("gate sub/a.txt:1"), "{}", out.stdout);
}

#[test]
fn dead_code_pub_in_binary_spares_a_librarys_test_build() {
    // Clippy builds a library's unit tests as a binary, where every public item another crate
    // uses looks unused. A real binary's unused public item still blocks.
    let config = r#"
[check.clippy]
run = "cargo clippy --all-targets --quiet --message-format=json"
stage = "working"
findings = { read = "cargo", lints = ["rustc"] }

[lints.rustc]
dead_code_pub_in_binary = "gate"
"#;
    let crate_toml = |name: &str, deps: &str| {
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             [dependencies]\n{deps}\n[lints]\nworkspace = true\n"
        )
    };
    let repo = Repo::new(
        config,
        &[
            (".gitignore", "target/\n"),
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"proto\", \"app\"]\nresolver = \"3\"\n\n\
                 [workspace.lints.rust]\ndead_code_pub_in_binary = \"warn\"\n",
            ),
            ("proto/Cargo.toml", &crate_toml("proto", "")),
            (
                "app/Cargo.toml",
                &crate_toml("app", "proto = { path = \"../proto\" }\n"),
            ),
            ("proto/src/lib.rs", "\n"),
            ("app/src/main.rs", "fn main() {}\n"),
        ],
    );
    repo.branch("feat/x");
    repo.write(
        "proto/src/lib.rs",
        "pub fn used_elsewhere() -> u8 {\n    1\n}\n\n\
         #[cfg(test)]\nmod tests {\n    #[test]\n    fn runs() {}\n}\n",
    );
    repo.write(
        "app/src/main.rs",
        "pub fn unused() {}\n\nfn main() {\n    let _ = proto::used_elsewhere();\n}\n",
    );
    let out = repo.fz(&["run", "clippy"]);
    assert!(!out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("gate app/src/main.rs:1"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("proto/src/lib.rs"), "{}", out.stdout);
}

/// A tool that reports a flag on an old line, does `then`, and is read as `findings` says.
fn reporting(then: &str, findings: &str) -> Repo {
    let config = format!(
        r#"
[check.lint]
run = '''
echo '{{"file":"src/a.txt","line":1,"level":"flag","message":"old"}}' > "$FEARLEZZ_OUT/findings.jsonl"
{then}
'''
stage = "working"
findings = {findings}
"#
    );
    let repo = Repo::new(&config, &[("src/a.txt", OLD)]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/a.txt", &format!("{OLD}five\n"));
    repo
}

#[test]
fn a_tool_that_crashes_after_a_finding_fails() {
    // The shell reports a signal as 128 and its number.
    for (then, told) in [
        ("exit 2", true),
        ("kill -9 $$", false),
        ("sh -c 'kill -9 $$'", false),
    ] {
        let out = reporting(then, "\"jsonl\"").fz(&["run", "lint"]);
        assert!(!out.ok, "{then}: {}", out.stdout);
        assert!(
            out.stdout.contains("fail lint: its tool ended with"),
            "{then}: {}",
            out.stdout
        );
        // A signal never means that a tool found problems.
        let exits = out.stdout.contains("exits = [2]");
        assert_eq!(exits, told, "{then}: {}", out.stdout);
    }
    let out = reporting("exit 1", "\"jsonl\"").fz(&["run", "lint"]);
    assert!(out.ok, "{}", out.stdout);
}

#[test]
fn a_check_can_say_with_which_exits_its_tool_reports_problems() {
    let repo = reporting("exit 2", "{ read = \"jsonl\", exits = [2] }");
    let out = repo.fz(&["run", "lint"]);
    assert!(out.ok, "{}", out.stdout);
    let repo = reporting("exit 1", "{ read = \"jsonl\", exits = [2] }");
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
}

/// A failing exit that failed the check only means problems once it reports findings, and those
/// may all be hints.
#[test]
fn reporting_findings_so_a_failing_exit_passes_weakens_the_proof() {
    let repo = reporting("exit 0", "\"jsonl\"");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    let with = |findings: &str| {
        repo.write("fearlezz.toml", &config.replace("\"jsonl\"", findings));
        repo.commit("config");
        repo.fz(&["run", "--ci"])
    };
    repo.git(&["checkout", "-q", "main"]);
    repo.write(
        "fearlezz.toml",
        &config.replace("findings = \"jsonl\"\n", ""),
    );
    repo.commit("no findings yet");
    repo.branch("feat/findings");
    let lowered = "{ read = \"jsonl\", on = \"everywhere\", level = \"gate\", lints = [\"ruff\"] }\n\
                   [lints.ruff]\nE501 = \"hint\"";
    let out = with(lowered);
    assert!(
        out.stdout.contains("weakens lint: its command"),
        "{}",
        out.stdout
    );
    let out = with("\"jsonl\"");
    assert!(!out.ok, "{}", out.stdout);
    let line =
        "weakens lint: its command may end with a failing exit when it reports problems (+1)";
    assert!(out.stdout.contains(line), "{}", out.stdout);
    for findings in [
        "{ read = \"jsonl\", exits = [] }",
        "{ read = \"jsonl\", on = \"everywhere\", level = \"gate\" }",
        "{ read = \"jsonl\", on = \"everywhere\", level = \"gate\", lints = [\"ruff\"] }\n\
         [lints.ruff]\nE501 = \"gate\"",
        // Each issue of the analyzer blocks, and so does a build of cargo that failed.
        "{ read = \"dart\", on = \"everywhere\" }",
        "{ read = \"cargo\", on = \"everywhere\" }",
    ] {
        let out = with(findings);
        assert!(
            !out.stdout.contains("weakens"),
            "{findings}: {}",
            out.stdout
        );
    }
}

#[test]
fn taking_more_exits_for_problems_weakens_the_proof() {
    let repo = reporting("exit 0", "\"jsonl\"");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    let with = |exits: &str| {
        let findings = format!("findings = {{ read = \"jsonl\", exits = [{exits}] }}");
        repo.write(
            "fearlezz.toml",
            &config.replace("findings = \"jsonl\"", &findings),
        );
        repo.fz(&["run", "--ci"])
    };
    let wider = with("1, 2");
    assert!(!wider.ok, "{}", wider.stdout);
    assert!(wider.stdout.contains("weakens lint: "), "{}", wider.stdout);
    let fewer = with("");
    assert!(fewer.ok, "{}\n{}", fewer.stdout, fewer.stderr);
}

#[test]
fn a_failing_cargo_whose_build_did_not_fail_is_not_excused_by_a_warning() {
    let warning = r#"{"reason":"compiler-message","manifest_path":"Cargo.toml","target":{"kind":["bin"]},"message":{"level":"warning","message":"unused","code":{"code":"dead_code"},"spans":[{"is_primary":true,"file_name":"src/a.txt","line_start":1,"line_end":1}],"children":[]}}"#;
    let ended = |built| format!("echo '{{\"reason\":\"build-finished\",\"success\":{built}}}'");
    for (build, fails) in [
        (ended(true), "fail lint (exit 101)"),
        (ended(false), "fail lint: blocking"),
        // Cargo itself crashed before its build ended.
        (String::new(), "fail lint (exit 101)"),
    ] {
        let config = format!(
            r#"
[check.lint]
run = '''
echo '{warning}'
{build}
exit 101
'''
stage = "working"
findings = "cargo"
"#
        );
        let repo = Repo::new(&config, &[("src/a.txt", OLD)]);
        repo.branch("feat/x");
        repo.fz(&["run", "--stage", "working", "--no-run"]);
        repo.write("src/a.txt", &format!("{OLD}five\n"));
        let out = repo.fz(&["run", "lint"]);
        // A build that failed without an error in sight blocks by a finding of its own.
        assert!(!out.ok, "{}", out.stdout);
        assert!(out.stdout.contains(fails), "{}", out.stdout);
    }
}

#[test]
fn an_old_lint_cargo_fails_its_build_on_still_blocks_nothing() {
    let config = r#"
[check.lint]
run = '''
echo '{"reason":"compiler-message","manifest_path":"Cargo.toml","target":{"kind":["bin"]},"message":{"level":"error","message":"unwrap","code":{"code":"clippy::unwrap_used"},"spans":[{"is_primary":true,"file_name":"src/a.txt","line_start":1,"line_end":1}],"children":[]}}'
echo '{"reason":"build-finished","success":false}'
exit 101
'''
stage = "working"
findings = "cargo"
"#;
    let repo = Repo::new(config, &[("src/a.txt", OLD)]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/a.txt", &format!("{OLD}five\n"));
    let out = repo.fz(&["run", "lint"]);
    assert!(out.ok, "{}", out.stdout);
}

/// A workspace whose crate `old` breaks a lint cargo fails its build on, read by cargo itself, with
/// the build script `script` of the crate `gen` new in the change.
fn beside_an_old_lint(script: &str) -> Repo {
    let config = r#"
[check.lint]
run = "cargo check --offline --quiet --keep-going --message-format=json"
stage = "working"
findings = "cargo"
"#;
    let named = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
    };
    let repo = Repo::new(
        config,
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"old\", \"gen\"]\nresolver = \"2\"\n",
            ),
            (".gitignore", "target\n"),
            ("old/Cargo.toml", &named("old")),
            ("old/src/lib.rs", "#![deny(dead_code)]\nfn old() {}\n"),
            ("gen/Cargo.toml", &named("gen")),
            ("gen/src/lib.rs", ""),
        ],
    );
    repo.branch("feat/x");
    repo.write("gen/build.rs", script);
    repo
}

#[test]
fn an_old_lint_never_hides_a_build_script_that_failed() {
    for fails in [
        "panic!(\"no schema\")",
        // It ends well, but says so.
        "println!(\"cargo::error=no schema\")",
        // Cargo cannot read what it prints.
        "println!(\"cargo::nonsense\")",
        "println!(\"cargo::rustc-flags=-Z x\")",
    ] {
        let script = format!("fn main() {{\n    {fails};\n}}\n");
        let out = beside_an_old_lint(&script).fz(&["run", "lint"]);
        assert!(!out.ok, "{fails}: {}", out.stdout);
        assert!(
            out.stdout.contains("the build script of gen v0.1.0 failed"),
            "{fails}: {}",
            out.stdout
        );
    }
    // Cargo refuses the new syntax for a crate that says it builds with an older Rust.
    let repo = beside_an_old_lint("fn main() {\n    println!(\"cargo::rerun-if-changed=x\");\n}\n");
    let manifest = std::fs::read_to_string(repo.path("gen/Cargo.toml")).unwrap();
    repo.write(
        "gen/Cargo.toml",
        &format!("{manifest}rust-version = \"1.70\"\n"),
    );
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("the build script of gen v0.1.0 failed"),
        "{}",
        out.stdout
    );
    // Its words are cargo's own only where cargo says them itself.
    let words = "fn main() {\n    let words = \"error: failed to run custom build command for `gen v0.1.0`\";\n    eprintln!(\"{words}\");\n    println!(\"{words}\");\n    println!(\"cargo:warning={words}\");\n}\n";
    let out = beside_an_old_lint(words).fz(&["run", "lint"]);
    assert!(out.ok, "{}", out.stdout);
}

/// What cargo leaves when the old lint on `src/a.txt` fails its build: `messages` on stdout and
/// `said` on stderr.
fn cargo_says(messages: &[&str], said: &str) -> Repo {
    cargo_in("sh cargo.sh", messages, said)
}

/// As [`cargo_says`], the check's command being `run`, in which `sh cargo.sh` is cargo.
fn cargo_in(run: &str, messages: &[&str], said: &str) -> Repo {
    let old = r#"{"reason":"compiler-message","manifest_path":"Cargo.toml","target":{"kind":["bin"]},"message":{"level":"error","message":"unwrap","code":{"code":"clippy::unwrap_used"},"spans":[{"is_primary":true,"file_name":"src/a.txt","line_start":1,"line_end":1}],"children":[]}}"#;
    let config = format!(
        "[check.lint]\nrun = \"\"\"{run}\"\"\"\nstage = \"working\"\nfindings = \"cargo\"\n"
    );
    let cargo = "cat messages.txt; cat said.txt >&2; exit 101\n";
    let repo = Repo::new(&config, &[("src/a.txt", OLD), ("cargo.sh", cargo)]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    let failed = r#"{"reason":"build-finished","success":false}"#;
    let mut lines = messages.to_vec();
    lines.extend([old, failed]);
    repo.write("messages.txt", &format!("{}\n", lines.join("\n")));
    repo.write("said.txt", said);
    repo
}

const BUILT: &str = r#"{"reason":"compiler-artifact","package_id":"path+file:///w/gen#0.1.0","target":{"kind":["custom-build"],"name":"build-script-build"}}"#;
const RAN: &str = r#"{"reason":"build-script-executed","package_id":"path+file:///w/gen#0.1.0"}"#;
const FINISHED: &str = r#"{"reason":"build-finished","success":true}"#;
const BROKE: &str = "error: failed to run custom build command for `gen v0.1.0 (/w/gen)`\n";

#[test]
fn a_build_script_failed_only_when_cargo_itself_says_so() {
    let named = |id: &str| BUILT.replace("path+file:///w/gen#0.1.0", id);
    let mut wrong = Vec::new();
    for (what, messages, said, fails) in [
        (
            "cargo said it",
            vec![BUILT.to_owned()],
            BROKE.to_owned(),
            true,
        ),
        (
            "in colour",
            vec![BUILT.to_owned()],
            BROKE.replace("error", "\u{1b}[1m\u{1b}[91merror\u{1b}[0m"),
            true,
        ),
        (
            "after a progress bar",
            vec![BUILT.to_owned()],
            BROKE.replace(
                "error",
                "[=>  ] 1/2: gen(build)\r\u{1b}[K\u{1b}[1m\u{1b}[91merror\u{1b}[0m",
            ),
            true,
        ),
        (
            "it logged an error",
            vec![BUILT.to_owned()],
            "error: gen@0.1.0: no schema\nerror: build script logged errors\n".to_owned(),
            true,
        ),
        (
            "it logged a warning",
            vec![BUILT.to_owned()],
            "warning: gen@0.1.0: error: no schema\n".to_owned(),
            false,
        ),
        (
            "its crate did not compile",
            vec![BUILT.to_owned()],
            "error: could not compile `gen` (lib) due to 1 previous error\n".to_owned(),
            false,
        ),
        (
            "a crate in a folder of another name",
            vec![named("path+file:///w/other#gen@0.1.0")],
            BROKE.to_owned(),
            true,
        ),
        (
            "as an older cargo names it",
            vec![named("gen 0.1.0 (path+file:///w/gen)")],
            BROKE.to_owned(),
            true,
        ),
        (
            "it ran for an earlier build",
            vec![BUILT.into(), RAN.into(), FINISHED.into(), BUILT.into()],
            BROKE.to_owned(),
            true,
        ),
        (
            "it ran once of twice",
            vec![BUILT.into(), BUILT.into(), RAN.into()],
            BROKE.to_owned(),
            true,
        ),
        (
            "only the old lint",
            vec![BUILT.into(), RAN.into()],
            String::new(),
            false,
        ),
        // Cargo skipped it once the lint had failed, and says nothing of it.
        ("never run", vec![BUILT.into()], String::new(), false),
        (
            "quoted and indented",
            vec![BUILT.into()],
            format!("  {BROKE}"),
            false,
        ),
        (
            "within a line",
            vec![BUILT.into()],
            format!("note: {BROKE}"),
            false,
        ),
        (
            "it ran",
            vec![BUILT.into(), RAN.into()],
            BROKE.to_owned(),
            false,
        ),
        ("no such script", vec![], BROKE.to_owned(), false),
        (
            "another version",
            vec![BUILT.into()],
            BROKE.replace("0.1.0", "0.2.0"),
            false,
        ),
        (
            "another crate",
            vec![named("path+file:///w/regen#0.1.0")],
            BROKE.to_owned(),
            false,
        ),
        (
            "an earlier build, which ended well",
            vec![BUILT.into(), FINISHED.into()],
            BROKE.to_owned(),
            false,
        ),
    ] {
        let messages: Vec<&str> = messages.iter().map(String::as_str).collect();
        let out = cargo_says(&messages, &said).fz(&["run", "lint"]);
        let named = out.stdout.contains("the build script of gen v0.1.0 failed");
        if out.ok == fails || named != fails {
            wrong.push(format!("{what}: {}", out.stdout));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An older Fearlezz passed a build script that failed beside an old lint, so only a pass of cargo's
/// findings that ended badly runs once more.
#[test]
fn a_stored_pass_that_may_hide_a_failed_build_script_runs_once_more() {
    let before = |result: &mut serde_json::Value| {
        result["outcome"] = "passed".into();
        result["readers"] = 3.into();
        result.as_object_mut().unwrap().remove("why");
    };
    let repo = cargo_says(&[BUILT], BROKE);
    repo.fz(&["run", "lint"]);
    edit_stored(&repo, before);
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    for wrong in ["1 reused", "unstable"] {
        assert!(!out.stdout.contains(wrong), "{wrong}\n{}", out.stdout);
    }

    // One that passes again is kept from then on.
    let repo = cargo_says(&[], "");
    repo.fz(&["run", "lint"]);
    edit_stored(&repo, before);
    for reused in ["0 reused", "1 reused"] {
        let out = repo.fz(&["run", "lint"]);
        assert!(out.ok, "{}", out.stdout);
        assert!(out.stdout.contains(reused), "{reused}\n{}", out.stdout);
    }

    // Nothing hides in one whose cargo ended well, in another tool's or in a test report.
    let ended_well = printing("cargo", &format!("{FINISHED}\n"));
    let junit = "echo '<testsuite><testcase name=\"a\"/></testsuite>' > \"$FEARLEZZ_OUT/junit.xml\"\nexit 1";
    let tested = reporting(junit, "\"jsonl\"\ntests = \"junit\"");
    for repo in [ended_well, reporting("exit 1", "\"jsonl\""), tested] {
        repo.fz(&["run", "lint"]);
        edit_stored(&repo, before);
        let out = repo.fz(&["run", "lint"]);
        assert!(out.stdout.contains("1 reused"), "{}", out.stdout);
    }
}

/// An exit after joined commands that keeps cargo's own hides neither what cargo kept from running
/// nor its build script that failed.
#[test]
fn cargo_before_an_exit_hides_neither_a_joined_command_nor_a_build_script() {
    let script = "the build script of gen v0.1.0 failed";
    let own = "a check of its own";
    for exit in ["exit", "exit $?", "exit 101"] {
        for (run, messages, said, why) in [
            ("test -e said.txt && sh cargo.sh", vec![], "", None),
            ("sh cargo.sh && touch ran", vec![], "", Some(own)),
            (
                "test -e said.txt && sh cargo.sh",
                vec![BUILT],
                BROKE,
                Some(script),
            ),
            ("sh cargo.sh && touch ran", vec![BUILT], BROKE, Some(script)),
        ] {
            let run = format!("{run} || {exit}");
            let out = cargo_in(&run, &messages, said).fz(&["run", "lint"]);
            assert_eq!(out.ok, why.is_none(), "{run}\n{}", out.stdout);
            assert!(
                out.stdout.contains(why.unwrap_or("")),
                "{run}\n{}",
                out.stdout
            );
        }
    }
    // Cargo does not end with 1 for a problem, so no finding ever explained that.
    let out = cargo_in("test -e said.txt && sh cargo.sh || exit 1", &[], "").fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
}

/// A pass from when cargo's builds were read as now may still hide a joined command before an exit,
/// though it says its joined commands were judged; one of cargo alone does not.
#[test]
fn a_stored_pass_of_cargo_before_an_exit_needs_the_newer_reader() {
    for (run, readers, stands) in [
        ("sh cargo.sh && touch ran || exit $?", 4, false),
        ("sh cargo.sh && touch ran || exit $?", 5, true),
        ("sh cargo.sh && touch ran || exit", 4, false),
        ("sh cargo.sh && touch ran || exit 101", 4, false),
        ("sh cargo.sh", 4, true),
        ("sh cargo.sh", 3, false),
        ("test -e said.txt && sh cargo.sh", 4, true),
    ] {
        let repo = cargo_in(run, &[], "");
        repo.fz(&["run", "lint"]);
        edit_stored(&repo, |result| {
            assert_eq!(result["exit_code"], 101, "{run}");
            assert_eq!(result["joined_judged"], true, "{run}");
            assert_eq!(result["readers"], 6, "{run}");
            result["outcome"] = "passed".into();
            result["readers"] = readers.into();
            result.as_object_mut().unwrap().remove("why");
        });
        let out = repo.fz(&["run", "lint"]);
        let reused = if stands { "1 reused" } else { "0 reused" };
        assert!(
            out.stdout.contains(reused),
            "{run} {readers}\n{}",
            out.stdout
        );
        // Only the one that hid something fails when it runs once more.
        let hid = run.contains("touch ran") && !stands;
        assert_eq!(out.ok, !hid, "{run} {readers}\n{}", out.stdout);
    }
}

#[test]
fn a_finding_does_not_excuse_stale_generated_files() {
    for exit in ["exit 0", "exit 1"] {
        let repo = reporting(
            &format!("echo new > gen.txt\n{exit}"),
            "\"jsonl\"\ngenerates = [\"gen.txt\"]",
        );
        repo.write("gen.txt", "old\n");
        repo.git(&["add", "gen.txt"]);
        let out = repo.fz(&["run", "lint"]);
        assert!(!out.ok, "{exit}: {}", out.stdout);
        assert!(out.stdout.contains("out of date"), "{exit}: {}", out.stdout);
    }
}

#[test]
fn a_finding_does_not_excuse_two_pictures_of_one_name() {
    let twice = "for f in a b; do echo x > \"$FEARLEZZ_OUT/$f.png\"; echo \"{\\\"kind\\\":\\\"still\\\",\\\"id\\\":\\\"home\\\",\\\"file\\\":\\\"$f.png\\\"}\" >> \"$FEARLEZZ_OUT/proof.jsonl\"; done";
    for exit in ["exit 0", "exit 1"] {
        let out = reporting(&format!("{twice}\n{exit}"), "\"jsonl\"").fz(&["run", "lint"]);
        assert!(!out.ok, "{exit}: {}", out.stdout);
        assert!(
            out.stdout.contains("two pictures are both named home"),
            "{exit}: {}",
            out.stdout
        );
    }
}

#[test]
fn a_report_that_breaks_off_does_not_explain_a_failing_exit() {
    let half = "printf '{\"file\":\"src/a.t' >> \"$FEARLEZZ_OUT/findings.jsonl\"\nexit 1";
    let out = reporting(half, "\"jsonl\"").fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("fail lint: findings.jsonl line 2"),
        "{}",
        out.stdout
    );
}

#[test]
fn findings_explain_only_the_exit_of_the_last_step_that_reported_them() {
    let report = r#"echo '{"file":"src/a.txt","line":1,"level":"flag","message":"old"}' > "$FEARLEZZ_OUT/findings.jsonl""#;
    for (steps, passes) in [
        // The step after it never ran.
        (vec![format!("{report}\nexit 1"), "true".into()], false),
        // Another tool failed than the one that reported.
        (vec![report.to_string(), "exit 1".into()], false),
        (vec!["true".into(), format!("{report}\nexit 1")], true),
        // It adds its own to those of the step before.
        (
            vec![
                report.to_string(),
                format!("{}\nexit 1", report.replace("> \"", ">> \"")),
            ],
            true,
        ),
    ] {
        let run: Vec<String> = steps.iter().map(|s| format!("'''\n{s}\n'''")).collect();
        let config = format!(
            "[check.lint]\nrun = [{}]\nstage = \"working\"\nfindings = \"jsonl\"\n",
            run.join(", ")
        );
        let repo = Repo::new(&config, &[("src/a.txt", OLD)]);
        repo.branch("feat/x");
        repo.fz(&["run", "--stage", "working", "--no-run"]);
        repo.write("src/a.txt", &format!("{OLD}five\n"));
        let out = repo.fz(&["run", "lint"]);
        assert_eq!(out.ok, passes, "{steps:?}: {}", out.stdout);
        let told = out.stdout.contains("a check of its own");
        assert_eq!(told, !passes, "{steps:?}: {}", out.stdout);
    }
}

/// Runs `lint` in [`joining`].
fn joined(run: &str, read: &str) -> common::Output {
    joining(run, read).fz(&["run", "lint"])
}

/// A project whose check `lint` runs `run`, reading findings as `read` says, beside tools of the
/// project that report a flag on an old line and exit 1 (`lint`), or 0 (`warn`), into the file
/// they are given or on stdout.
fn joining(run: &str, read: &str) -> Repo {
    let config = format!(
        "[check.lint]\nrun = '''\n{run}\n'''\nstage = \"working\"\nfindings = \"{read}\"\n"
    );
    let repo = Repo::new(&config, &[("src/a.txt", OLD), ("sub/b.txt", "b\n")]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/a.txt", &format!("{OLD}five\n"));
    let yaml = "src/a.txt:1:1: [warning] old (rule)";
    let sarif = r#"{"runs":[{"results":[{"ruleId":"r","level":"note","message":{"text":"old"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"src/a.txt"},"region":{"startLine":1}}}]}]}]}"#;
    for (tool, exit) in [("lint", 1), ("warn", 0)] {
        // Each report of another length, so one tells apart from the other.
        let report = if read == "yamllint" {
            yaml.to_string()
        } else {
            sarif.replace("old", if exit == 1 { "old problem" } else { "old" })
        };
        executable(
            &repo.path(&format!("node_modules/.bin/{tool}")),
            format!("#!/bin/sh\n[ -z \"$1\" ] || exec >\"$1\"\necho '{report}'\nexit {exit}\n"),
        );
    }
    repo
}

/// Leaves a result as a Fearlezz stored it that could read every report but passed a joined
/// command that never ran.
fn passed_by_its_findings_alone(result: &mut serde_json::Value) {
    let result = result.as_object_mut().unwrap();
    result.insert("outcome".into(), "passed".into());
    for key in ["why", "joined_judged"] {
        result.remove(key);
    }
    assert_eq!(result["reports_read"], true);
}

#[test]
fn a_stored_pass_that_may_hide_a_joined_command_that_never_ran_runs_once_more() {
    let repo = joining("lint && touch ran", "yamllint");
    repo.fz(&["run", "lint"]);
    edit_stored(&repo, passed_by_its_findings_alone);
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains("a check of its own"), "{}", out.stdout);
    for wrong in ["1 reused", "unstable"] {
        assert!(!out.stdout.contains(wrong), "{wrong}\n{}", out.stdout);
    }

    // One that passes again is kept from then on.
    let repo = joining("cd sub && lint", "yamllint");
    repo.fz(&["run", "lint"]);
    edit_stored(&repo, passed_by_its_findings_alone);
    for reused in ["0 reused", "1 reused"] {
        let out = repo.fz(&["run", "lint"]);
        assert!(out.ok, "{}", out.stdout);
        assert!(out.stdout.contains(reused), "{reused}\n{}", out.stdout);
    }
}

#[test]
fn a_stored_pass_no_joined_command_can_hide_in_is_still_reused() {
    for run in [
        // Each command ran, or the script had ended with another exit.
        "warn && test -e src/a.txt",
        // It joins nothing.
        "lint",
        // Another way to join, which is judged by its exit alone now too.
        "true && true; lint",
    ] {
        let repo = joining(run, "yamllint");
        repo.fz(&["run", "lint"]);
        edit_stored(&repo, passed_by_its_findings_alone);
        let out = repo.fz(&["run", "lint"]);
        assert!(out.stdout.contains("1 reused"), "{run}\n{}", out.stdout);
    }
}

#[test]
fn an_old_finding_never_hides_a_joined_command_that_did_not_run_or_failed() {
    let out = r#""$FEARLEZZ_OUT/findings.sarif""#;
    let mut wrong = Vec::new();
    for run in [
        // The linter's exit for its old finding keeps the other from running.
        "lint && touch ran".to_string(),
        format!("lint {out} && touch ran"),
        format!("lint {out} &&\n  # then\n  touch ran"),
        format!("cd sub && lint {out} && touch ran"),
        format!("(cd sub && lint {out} && touch ran)"),
        format!("{{ lint {out} && touch ran; }}"),
        format!("lint {out} && touch ran && echo ok"),
        format!("echo first; lint {out} && touch ran"),
        // It ran, and it is what failed.
        "warn && false".to_string(),
        format!("warn {out} && false"),
        format!("warn {out} && {{ echo 'error: b.ts'; exit 1; }}"),
    ] {
        let out = joined(&run, "sarif");
        if out.ok || !out.stdout.contains("a check of its own") {
            wrong.push(format!("{run}\n{}", out.stdout));
        }
    }
    // What another tool prints is no report, though the reader passes over it.
    for run in [
        "lint && touch ran",
        "warn && { echo 'no such type'; exit 1; }",
    ] {
        let out = joined(run, "yamllint");
        if out.ok || !out.stdout.contains("a check of its own") {
            wrong.push(format!("yamllint: {run}\n{}", out.stdout));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn commands_joined_before_the_linter_leave_its_old_findings_passing() {
    let out = r#""$FEARLEZZ_OUT/findings.sarif""#;
    let mut wrong = Vec::new();
    for run in [
        "cd sub && lint".to_string(),
        format!("cd sub && lint {out}"),
        "echo prepares >&2 && lint".to_string(),
        format!("(cd sub && lint {out})"),
        format!("X='a && b' && test \"$X\" = \"a && b\" && lint {out}"),
        format!("export D=\"$(cd sub && pwd)\" && cd \"$D\" && test -e b.txt && lint {out}"),
        format!("set -eu; set -C; cd sub && lint {out}"),
        // Both report.
        format!("warn {out} && lint {out}"),
        // What follows only says that all went well.
        format!("lint {out} && echo 'no problems'"),
        // Nor does going back to where it began.
        format!("cd sub && lint {out} && cd .."),
        format!("X=1 && lint {out} && unset X"),
        // A pattern's bracket inside a substitution, whose text the mark must not change.
        format!("lint {out}; cd sub && test \"$(case a in a) echo \"p && q\";; esac)\" = 'p && q'"),
        // Nothing failed.
        format!("warn {out} && true"),
        format!("warn {out} && touch ran"),
        // Not a join of its last command: judged by its exit alone.
        format!("lint {out} # && touch ran"),
        format!("true && true; lint {out}"),
        format!("test -e none && true || lint {out}"),
    ] {
        let out = joined(&run, "sarif");
        if !out.ok {
            wrong.push(format!("{run}\n{}{}", out.stdout, out.stderr));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    for run in [
        "warn && lint",
        "echo prepares && lint",
        "lint && echo ok >&2",
        "lint; code=$?; cd sub && exit $code",
    ] {
        let out = joined(run, "yamllint");
        assert!(out.ok, "{run}: {}\n{}", out.stdout, out.stderr);
    }
    // No findings: the exit alone says how it went.
    assert!(joined("true && true", "sarif").ok);
    assert!(!joined("true && false", "sarif").ok);
}

/// A plain `|| exit 1` at the end only hands a failure on, so it hides no more than its absence.
#[test]
fn an_exit_after_joined_commands_never_hides_one_that_did_not_run_or_failed() {
    let out = r#""$FEARLEZZ_OUT/findings.sarif""#;
    let mut wrong = Vec::new();
    for run in [
        // The linter's old finding keeps the other from running.
        "lint && touch ran || exit 1".to_string(),
        format!("lint {out} && touch ran || exit 1"),
        format!("lint {out} && touch ran || exit"),
        format!("lint {out} && touch ran || exit $?"),
        format!("lint {out} && touch ran ||\n  # or else\n  exit 1;"),
        format!("lint {out} && touch ran && echo ok || exit 1"),
        format!("lint {out} && touch ran || exit 1 && echo ok"),
        format!("(cd sub && lint {out} && touch ran || exit 1)"),
        format!("lint {out} && {{ touch ran && touch more; }} || exit 1"),
        format!("warn {out} && {{ lint {out} && touch ran; }} || exit 1"),
        format!("warn {out} && {{ lint {out} && touch ran || exit 1; }}"),
        // It ran, and it is what failed.
        "warn && false || exit 1".to_string(),
        format!("warn {out} && false || exit 1"),
        format!("warn {out} && sh -c 'exit 2' || exit 1"),
    ] {
        let out = joined(&run, "sarif");
        if out.ok || !out.stdout.contains("a check of its own") {
            wrong.push(format!("{run}\n{}", out.stdout));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn an_exit_after_the_linter_leaves_its_old_findings_passing() {
    let out = r#""$FEARLEZZ_OUT/findings.sarif""#;
    let mut wrong = Vec::new();
    for run in [
        "lint || exit 1".to_string(),
        "cd sub && lint || exit 1".to_string(),
        format!("cd sub && lint {out} || exit 1"),
        format!("(cd sub && lint {out} || exit $?)"),
        format!("warn {out} && lint {out} || exit 1"),
        format!("lint {out} && echo 'no problems' || exit 1"),
        format!("lint {out} || exit 1 && echo ok"),
        format!("echo 'a && b || exit 1' >&2 && lint {out} || exit 1"),
        // Nothing failed.
        format!("warn {out} && touch ran || exit 1"),
        // Another command stands in, and what it says counts.
        format!("test -e none && touch ran || lint {out}"),
        format!("lint {out} && touch ran || true"),
        format!("lint {out} && touch ran || exit 0"),
    ] {
        let out = joined(&run, "sarif");
        if !out.ok {
            wrong.push(format!("{run}\n{}{}", out.stdout, out.stderr));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// An older Fearlezz passed a joined command that never ran before an `|| exit 1`, so only a pass
/// of such a check that ended badly runs once more.
#[test]
fn a_stored_pass_that_may_hide_a_command_before_an_exit_runs_once_more() {
    let before = |result: &mut serde_json::Value| {
        result["outcome"] = "passed".into();
        result["readers"] = 4.into();
        result.as_object_mut().unwrap().remove("why");
        assert_eq!(result["joined_judged"], true);
    };
    let repo = joining("lint && touch ran || exit 1", "yamllint");
    repo.fz(&["run", "lint"]);
    edit_stored(&repo, before);
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    for wrong in ["1 reused", "unstable"] {
        assert!(!out.stdout.contains(wrong), "{wrong}\n{}", out.stdout);
    }

    // One that passes again is kept from then on.
    let repo = joining("cd sub && lint || exit 1", "yamllint");
    repo.fz(&["run", "lint"]);
    edit_stored(&repo, before);
    for reused in ["0 reused", "1 reused"] {
        let out = repo.fz(&["run", "lint"]);
        assert!(out.ok, "{}", out.stdout);
        assert!(out.stdout.contains(reused), "{reused}\n{}", out.stdout);
    }

    for run in [
        // It ended well.
        "warn && test -e src/a.txt || exit 1",
        // Judged as before: no exit after it, or nothing joined before that.
        "cd sub && lint",
        "lint || exit 1",
    ] {
        let repo = joining(run, "yamllint");
        repo.fz(&["run", "lint"]);
        edit_stored(&repo, before);
        let out = repo.fz(&["run", "lint"]);
        assert!(out.stdout.contains("1 reused"), "{run}\n{}", out.stdout);
    }
}

#[test]
fn a_failed_test_beside_findings_is_told_by_the_runners_own_exit() {
    for code in [1, 100] {
        let then = format!("echo '---- adds stdout ----'\necho '1 passed; 1 failed'\nexit {code}");
        let findings = "\"jsonl\"\ntests = { count = '(\\d+) passed; (\\d+) failed', failed = '(?m)^---- (.+?) stdout ----$' }";
        let out = reporting(&then, findings).fz(&["run", "lint"]);
        assert!(!out.ok, "{}", out.stdout);
        let fails = format!("fail lint (exit {code})");
        assert!(out.stdout.contains(&fails), "{fails}: {}", out.stdout);
    }
}

#[test]
fn a_scanner_told_never_to_fail_on_what_it_finds_only_fails_by_crashing() {
    for (piece, check, tool) in [
        ("safety", "gitleaks", "gitleaks"),
        ("betterleaks", "betterleaks", "betterleaks"),
        ("trufflehog", "trufflehog", "trufflehog"),
        ("actions", "zizmor", "zizmor"),
    ] {
        let config = format!("use = [\"{piece}\"]\n[check.{check}]\nstage = \"working\"\n");
        let repo = Repo::new(&config, &[("src/a.txt", OLD)]);
        repo.branch("feat/x");
        repo.fz(&["run", "--stage", "working", "--no-run"]);
        repo.write("src/a.txt", &format!("{OLD}five\n"));
        // As gitleaks does after a partial scan: what it found so far, then exit 1.
        executable(
            &repo.path(&format!("node_modules/.bin/{tool}")),
            r#"#!/bin/sh
echo '{"runs":[{"results":[{"ruleId":"r","level":"note","message":{"text":"old"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"src/a.txt"},"region":{"startLine":1}}}]}]}]}'
exit 1
"#,
        );
        let out = repo.fz(&["run", check]);
        assert!(!out.ok, "{piece}: {}\n{}", out.stdout, out.stderr);
        assert!(
            out.stdout.contains("its tool ended with exit code 1"),
            "{piece}: {}",
            out.stdout
        );
    }
}

/// A linter that ends well and prints `report`, or leaves it as `jsonl` findings, read as
/// `read`. The change adds line 5 to src/a.txt.
fn printing(read: &str, report: &str) -> Repo {
    let into = if read == "jsonl" {
        " > \"$FEARLEZZ_OUT/findings.jsonl\""
    } else {
        ""
    };
    let config = format!(
        "[check.lint]\nrun = '''cat report.txt{into}'''\nstage = \"working\"\nfindings = \"{read}\"\n"
    );
    let repo = Repo::new(&config, &[("src/a.txt", OLD), ("report.txt", report)]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    repo.write("src/a.txt", &format!("{OLD}five\n"));
    repo
}

/// A tool that ended well says nothing about a report nobody could read.
#[test]
fn a_report_nobody_can_read_fails_though_the_tool_ended_well() {
    for (read, report, said) in [
        ("sarif", "No files to lint.\n", "SARIF: "),
        ("sarif", r#"{"runs":[{"results":[{"ruleId":"r","#, "SARIF: "),
        ("sarif", "{}", "SARIF: "),
        ("sarif", "[]", "SARIF: "),
        ("sarif", r#"{"runs":null}"#, "SARIF: "),
        ("sarif", r#"{"runs":["x"]}"#, "SARIF: "),
        ("sarif", r#"{"runs":[{"results":{}}]}"#, "SARIF: "),
        ("sarif", r#"{"runs":[{"results":["x"]}]}"#, "SARIF: "),
        ("sarif", r#"{"runs":[{"results":[{}]}]}"#, "SARIF: "),
        (
            "eslint",
            r#"[{"messages":[{"ruleId":"r","severity":2}]}]"#,
            "ESLint JSON: ",
        ),
        (
            "cargo",
            "{\"reason\":\"compiler-message\",\"message\":{\"level\":\"warning\",\"message\":\"m\",\"spans\":[{\"is_primary\":true}]}}\n",
            "cargo line 1",
        ),
        ("eslint", "> app@1.0.0 lint\n[]\n", "ESLint JSON: "),
        ("eslint", "{}", "ESLint JSON: "),
        ("eslint", r#"[{"filePath":"a.js"}]"#, "ESLint JSON: "),
        (
            "eslint",
            r#"[{"filePath":"a.js","messages":["x"]}]"#,
            "ESLint JSON: ",
        ),
        ("terraform", "Success!\n", "validate -json: "),
        ("terraform", r#"{"valid":true}"#, "validate -json: "),
        (
            "terraform",
            r#"{"valid":false,"diagnostics":["x"]}"#,
            "validate -json: ",
        ),
        ("jsonl", "{\"file\":\"src/a.t", "findings.jsonl line 1"),
        (
            "jsonl",
            "{\"path\":\"src/a.txt\"}\n",
            "findings.jsonl line 1",
        ),
        ("cargo", "{\"reason\":\"compiler-mess", "cargo line 1"),
        (
            "cargo",
            "{\"reason\":\"compiler-message\"}\n",
            "cargo line 1",
        ),
        ("dart", "ERROR|LINT|X|src/a.txt|fi", "dart line 1"),
        (
            "svelte",
            "1794884543135 {\"type\":\"ERR",
            "svelte-check line",
        ),
        (
            "svelte",
            "1794884543135 {\"kind\":\"x\"}\n",
            "svelte-check line",
        ),
        ("yamllint", "a.yaml:1:1: [err", "yamllint line 1"),
    ] {
        let out = printing(read, report).fz(&["run", "lint"]);
        assert!(!out.ok, "{read} {report}: {}", out.stdout);
        assert!(
            out.stdout.contains(&format!("fail lint: {said}")),
            "{read} {report}: {}",
            out.stdout
        );
        assert!(
            out.stdout
                .contains("fix: make its command leave what the check reads"),
            "{read} {report}: {}",
            out.stdout
        );
    }
}

/// What the tools print when they found nothing, and the lines for people around a report.
#[test]
fn a_report_that_says_nothing_was_found_passes() {
    let no_diagnostics = r#"{"format_version":"1.0","valid":true,"error_count":0,"warning_count":0,"diagnostics":[]}"#;
    for (read, report) in [
        ("sarif", ""),
        ("sarif", r#"{"version":"2.1.0","runs":[]}"#),
        ("sarif", r#"{"runs":[{"tool":{},"results":[]}]}"#),
        ("sarif", r#"{"runs":[{"tool":{},"results":null}]}"#),
        ("sarif", r#"{"runs":[{"tool":{}}]}"#),
        // Tools on Windows begin their files so.
        ("sarif", "\u{feff}{\"runs\":[{\"results\":[]}]}"),
        ("eslint", "[]"),
        ("eslint", r#"[{"filePath":"a.js","messages":[]}]"#),
        ("terraform", no_diagnostics),
        ("jsonl", ""),
        ("jsonl", "\n\n"),
        (
            "cargo",
            "running 1 test\n{\"a\":1}\n{\"reason\":\"compiler-artifact\"}\n\
             {\"reason\":\"compiler-message\",\"message\":{\"level\":\"help\",\"message\":\"m\"}}\n\
             {\"reason\":\"build-finished\",\"success\":true}\n",
        ),
        ("dart", "Analyzing app...\nNo issues found!\na | b | c\n"),
        (
            "dart",
            "| a | b | c | d | e | f | g |\nName|b|c|d|e|f|g|h\n",
        ),
        (
            "svelte",
            "Generated {3 files}\nconfig {\"a\":1}\n200 {ok}\n1794884543133 START \"/repo\"\n\
             1794884543135 COMPLETED 105 FILES 0 ERRORS 0 WARNINGS 0 FILES_WITH_PROBLEMS\n",
        ),
        ("yamllint", ""),
        ("yamllint", "using python: [3.14]\n"),
        (
            "yamllint",
            "a.py:12: [E501] too long\n12:30: [info] starting\n",
        ),
    ] {
        let out = printing(read, report).fz(&["run", "lint"]);
        assert!(out.ok, "{read} {report}: {}\n{}", out.stdout, out.stderr);
    }
}

#[test]
fn the_findings_beside_a_line_nobody_can_read_are_still_listed() {
    let report = "{\"file\":\"src/a.txt\",\"line\":5,\"level\":\"flag\",\"message\":\"look here\"}\n\
                  {\"file\":\"src/a.t\n\
                  {\"file\":\"src/a.txt\",\"line\":5,\"level\":\"hint\",\"message\":\"and here\"}\n";
    let out = printing("jsonl", report).fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    for line in [
        "fail lint: findings.jsonl line 2",
        "flag src/a.txt:5  look here",
        "hint src/a.txt:5  and here",
    ] {
        assert!(out.stdout.contains(line), "{line}: {}", out.stdout);
    }
}

/// Such a scanner fails for nothing it finds, so only its report says it broke off.
#[test]
fn a_scanner_that_never_fails_still_leaves_a_report_that_can_be_read() {
    let out = reporting(
        "echo oops >> \"$FEARLEZZ_OUT/findings.jsonl\"",
        "{ read = \"jsonl\", exits = [] }",
    )
    .fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("fail lint: findings.jsonl line 2"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_report_that_is_no_file_cannot_be_read() {
    let out = reporting(
        "rm \"$FEARLEZZ_OUT/findings.jsonl\"\nmkdir \"$FEARLEZZ_OUT/findings.jsonl\"",
        "\"jsonl\"",
    )
    .fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("fail lint: findings.jsonl: "),
        "{}",
        out.stdout
    );
}

/// ESLint, terraform, cargo and svelte-check write a report also when they find nothing, so one
/// that is not there, or that does not say the tool got to its end, is no pass.
#[test]
fn a_tool_that_always_leaves_a_report_fails_without_one() {
    let started = "1794884543133 START \"/repo\"\n";
    let old = "1794884543134 {\"type\":\"WARNING\",\"filename\":\"src/a.txt\",\"start\":{\"line\":0,\"character\":0},\"end\":{\"line\":0,\"character\":1},\"message\":\"old\",\"code\":\"c\"}\n";
    for (read, report, said) in [
        ("eslint", "", "no ESLint JSON on stdout"),
        ("eslint", "\n", "no ESLint JSON on stdout"),
        ("terraform", "", "no validate -json document on stdout"),
        ("cargo", "", "no build-finished message on stdout"),
        (
            "cargo",
            "running 1 test\n{\"reason\":\"compiler-artifact\"}\n",
            "no build-finished message on stdout",
        ),
        ("svelte", "", "no COMPLETED line on stdout"),
        ("svelte", started, "no COMPLETED line on stdout"),
        (
            "svelte",
            "COMPLETED the sync\n",
            "no COMPLETED line on stdout",
        ),
    ] {
        let out = printing(read, report).fz(&["run", "lint"]);
        assert!(!out.ok, "{read} {report}: {}", out.stdout);
        let line = format!("fail lint: its tool left no findings report ({said})");
        assert!(
            out.stdout.contains(&line),
            "{read} {report}: {}",
            out.stdout
        );
    }
    // An old problem explains the exit, but not that the rest was never looked at.
    let broken = format!("{started}{old}");
    let whole = format!(
        "{broken}1794884543135 COMPLETED 1 FILES 0 ERRORS 1 WARNINGS 1 FILES_WITH_PROBLEMS\n"
    );
    for (report, ok) in [(&broken, false), (&whole, true)] {
        let repo = printing("svelte", report);
        let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
        repo.write(
            "fearlezz.toml",
            &config.replace("cat report.txt", "cat report.txt; exit 1"),
        );
        let out = repo.fz(&["run", "lint"]);
        assert_eq!(out.ok, ok, "{report}: {}\n{}", out.stdout, out.stderr);
    }
}

/// A command that fails says so itself.
#[test]
fn a_tool_that_failed_without_a_report_is_told_by_its_exit() {
    let repo = printing("eslint", "");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    repo.write("fearlezz.toml", &config.replace("cat report.txt", "exit 1"));
    let out = repo.fz(&["run", "lint"]);
    assert!(out.stdout.contains("fail lint (exit 1)"), "{}", out.stdout);
}

/// Any tool may write SARIF or jsonl, so the check says whether its own always does.
#[test]
fn a_check_can_say_whether_its_tool_may_be_silent() {
    let ran = |run: &str, findings: &str| {
        let config = format!(
            "[check.lint]\nrun = '''{run}'''\nstage = \"working\"\nfindings = {findings}\n"
        );
        let repo = Repo::new(&config, &[("src/a.txt", OLD)]);
        repo.branch("feat/x");
        repo.fz(&["run", "--stage", "working", "--no-run"]);
        repo.write("src/a.txt", &format!("{OLD}five\n"));
        repo.fz(&["run", "lint"])
    };
    let file = "\"$FEARLEZZ_OUT/findings.sarif\"";
    let clean = r#"{"runs":[{"results":[]}]}"#;
    let strict = "{ read = \"sarif\", silent = false }";
    for (run, findings, ok) in [
        ("true".to_string(), "\"sarif\"", true),
        ("true".into(), strict, false),
        (format!("echo '{clean}'"), strict, true),
        (format!("echo '{clean}' > {file}"), strict, true),
        (format!(": > {file}"), strict, false),
        // The words of a tool that wrote no file are no report.
        (format!("echo No files to lint; : {file}"), strict, false),
        ("true".into(), "{ read = \"jsonl\", silent = false }", false),
        (
            ": > \"$FEARLEZZ_OUT/findings.jsonl\"".into(),
            "{ read = \"jsonl\", silent = false }",
            true,
        ),
        ("true".into(), "{ read = \"eslint\", silent = true }", true),
    ] {
        let out = ran(&run, findings);
        assert_eq!(
            out.ok, ok,
            "{run} {findings}: {}\n{}",
            out.stdout, out.stderr
        );
        let told = out.stdout.contains("its tool left no findings report");
        assert_eq!(told, !ok, "{run} {findings}: {}", out.stdout);
    }
    let out = ran("true", "{ read = \"yamllint\", silent = false }");
    let said = "yamllint prints nothing when it finds nothing";
    assert!(!out.ok && out.stderr.contains(said), "{}", out.stderr);
}

/// Each scanner of a built in piece writes its SARIF also when it finds nothing.
#[test]
fn a_built_in_scanner_that_leaves_no_report_fails() {
    for (piece, check, tool) in [
        ("safety", "gitleaks", "gitleaks"),
        ("betterleaks", "betterleaks", "betterleaks"),
        ("trufflehog", "trufflehog", "trufflehog"),
        ("actions", "zizmor", "zizmor"),
        ("biome", "biome-lint", "biome"),
        ("oxlint", "oxlint", "oxlint"),
        ("osv-scanner", "osv-scanner", "osv-scanner"),
        ("python", "ruff", "ruff"),
        ("go", "golangci-lint", "golangci-lint"),
        ("kotlin", "ktlint", "ktlint"),
        ("kotlin", "detekt", "detekt"),
    ] {
        let config = format!("use = [\"{piece}\"]\n[check.{check}]\nstage = \"working\"\n");
        let repo = Repo::new(&config, &[("src/a.txt", OLD)]);
        repo.branch("feat/x");
        repo.fz(&["run", "--stage", "working", "--no-run"]);
        repo.write("src/a.txt", &format!("{OLD}five\n"));
        let bin = repo.path(&format!("node_modules/.bin/{tool}"));
        executable(&bin, "#!/bin/sh\nexit 0\n");
        let out = repo.fz(&["run", check]);
        assert!(
            out.stdout
                .contains(&format!("fail {check}: its tool left no findings report")),
            "{piece}: {}\n{}",
            out.stdout,
            out.stderr
        );
    }
}

#[test]
fn letting_a_tool_be_silent_weakens_the_proof() {
    let repo = printing("eslint", "[]");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    let with = |findings: &str| {
        repo.write(
            "fearlezz.toml",
            &config.replace("findings = \"eslint\"", &format!("findings = {findings}")),
        );
        repo.fz(&["run", "--ci"])
    };
    let out = with("{ read = \"eslint\", silent = true }");
    assert!(!out.ok, "{}", out.stdout);
    let line = "weakens lint: its tool may leave no findings report";
    assert!(out.stdout.contains(line), "{}", out.stdout);
    let out = with("{ read = \"eslint\", silent = false }");
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

/// Silence is named beside whatever else a change weakens, also for one project's copy of a check,
/// and naming the silence a tool may have already, or taking it away, weakens nothing.
#[test]
fn silence_is_named_beside_what_else_weakens_and_for_each_copy() {
    let config = |silent: bool, lints: &str, more: &str| {
        format!(
            "[env]\nup = \"true\"\n[check.lint]\nrun = \"echo '[]'\"\neach = \"package.json\"\n\
             stage = \"working\"\n{more}\n[check.lint.findings]\nread = \"eslint\"\n\
             silent = {silent}\nlints = [\"eslint\"]\n[lints.eslint]\neqeqeq = \"gate\"\n{lints}"
        )
    };
    let services = "needs = [\"services\"]";
    let own = |silent: bool| format!("[check.\"lint/ee\".findings]\nsilent = {silent}\n");
    let silent = |id: &str| format!("weakens {id}: its tool may leave no findings report");
    let mut wrong = Vec::new();
    for (what, was, now, expected) in [
        (
            "with a lint exception and no services",
            config(false, "", services),
            config(true, "no-var = \"off\"\n", ""),
            vec![
                "weakens lint/ee: it no longer gets the services of [env]".to_string(),
                silent("lint/ee"),
                "weakens lint/web: it no longer gets the services of [env]".to_string(),
                silent("lint/web"),
                "weakens lints.eslint.no-var: it is added at off, and without it a finding may be a gate".to_string(),
            ],
        ),
        (
            "one copy",
            config(false, "", ""),
            config(false, &own(true), ""),
            vec![silent("lint/ee")],
        ),
        (
            "taken away",
            config(true, "", ""),
            config(false, "", ""),
            vec![],
        ),
        (
            "one copy keeps what it had",
            config(false, &own(true), ""),
            config(false, &own(true), services),
            vec![],
        ),
    ] {
        let repo = Repo::new(&was, &[("web/package.json", "{}\n"), ("ee/package.json", "{}\n")]);
        repo.branch("feat/x");
        repo.write("fearlezz.toml", &now);
        repo.commit("config");
        let out = repo.fz(&["run", "--ci"]).stdout;
        assert!(out.contains("passed lint/ee"), "{what}: {out}");
        let mut found: Vec<&str> = out.lines().filter(|l| l.starts_with("weakens ")).collect();
        let mut expected: Vec<&str> = expected.iter().map(String::as_str).collect();
        found.sort_unstable();
        expected.sort_unstable();
        if found != expected {
            wrong.push(format!("{what}: {found:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A report the check of a project had to leave stays asked for when the project moves: by the
/// shared check, whatever the new folder, and by a table of its own where the new folder holds the
/// old project or lies in it. A project beside it that is silent by its own table may be another.
#[test]
fn a_project_that_moves_keeps_the_report_its_check_had_to_leave() {
    let config = |findings: &str, own: &str| {
        format!(
            "[check.lint]\nrun = \"echo '[]'\"\neach = \"package.json\"\nstage = \"working\"\n\
             {findings}\n{own}"
        )
    };
    let strict = "findings = { read = \"eslint\" }";
    let loose = "findings = { read = \"eslint\", silent = true }";
    let own = |folder: &str, silent: bool| {
        format!("[check.\"lint/{folder}\".findings]\nsilent = {silent}\n")
    };
    let none = String::new;
    let silent = |folder: &str| {
        vec![format!(
            "weakens lint/{folder}: its tool may leave no findings report"
        )]
    };
    let mut wrong = Vec::new();
    for (what, was, now, gone, new, expected) in [
        (
            "renamed, silent by the shared check",
            config(strict, &none()),
            config(loose, &none()),
            &["ee"][..],
            &["app"][..],
            silent("ee"),
        ),
        (
            "renamed, another reader that may be silent",
            config(strict, &none()),
            config("findings = \"yamllint\"", &none()),
            &["ee"],
            &["app"],
            silent("ee"),
        ),
        (
            "renamed, no findings any more",
            config(strict, &none()),
            config("", &none()),
            &["ee"],
            &["app"],
            vec!["weakens lint/ee: it no longer reports findings".into()],
        ),
        (
            "joins one above, silent by its own table",
            config(strict, &none()),
            config(strict, &own("a", true)),
            &["a/b"],
            &["a"],
            silent("a/b"),
        ),
        (
            "split, one silent by its own table",
            config(strict, &none()),
            config(strict, &own("ee/x", true)),
            &["ee"],
            &["ee/x", "ee/y"],
            silent("ee"),
        ),
        (
            "renamed only",
            config(strict, &none()),
            config(strict, &none()),
            &["ee"],
            &["app"],
            vec![],
        ),
        (
            "beside it, silent by its own table",
            config(strict, &none()),
            config(strict, &own("tools", true)),
            &["ee"],
            &["tools"],
            vec![],
        ),
        (
            "beside it, silent as the shared check was",
            config(loose, &own("ee", false)),
            config(loose, &none()),
            &["ee"],
            &["tools"],
            vec![],
        ),
        (
            "removed",
            config(strict, &none()),
            config(strict, &none()),
            &["ee"],
            &[],
            vec![],
        ),
    ] {
        let mut files = vec![("web/package.json".to_string(), "{}\n")];
        // A project that stays names what the shared check no longer asks, so it is only there
        // where the shared check stays as it was.
        if was.contains(strict) != now.contains(strict) {
            files.clear();
        }
        for folder in gone {
            files.push((format!("{folder}/package.json"), "{}\n"));
            files.push((format!("{folder}/main.js"), "one\n"));
        }
        let files: Vec<(&str, &str)> = files.iter().map(|(f, t)| (f.as_str(), *t)).collect();
        let repo = Repo::new(&was, &files);
        repo.branch("feat/x");
        for folder in gone {
            std::fs::remove_file(repo.path(&format!("{folder}/package.json"))).unwrap();
        }
        for folder in new {
            repo.write(&format!("{folder}/package.json"), "{}\n");
        }
        repo.write("fearlezz.toml", &now);
        repo.commit("move");
        let out = repo.fz(&["run", "--ci"]).stdout;
        assert!(out.contains("checks to run"), "{what}: {out}");
        let found: Vec<&str> = out.lines().filter(|l| l.starts_with("weakens ")).collect();
        if found != expected {
            wrong.push(format!("{what}: {found:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A project above one that was removed whole, not joined, is another project.
#[test]
fn a_project_above_a_removed_one_may_be_silent_by_its_own_table() {
    let config = "[check.lint]\nrun = \"echo '[]'\"\neach = \"package.json\"\nstage = \"working\"\n\
                  findings = { read = \"eslint\" }\n";
    let repo = Repo::new(
        config,
        &[("a/b/package.json", "{}\n"), ("a/b/main.js", "one\n")],
    );
    repo.branch("feat/x");
    std::fs::remove_dir_all(repo.path("a/b")).unwrap();
    repo.write("a/package.json", "{}\n");
    let own = "[check.\"lint/a\".findings]\nsilent = true\n";
    repo.write("fearlezz.toml", &format!("{config}{own}"));
    repo.commit("another");
    let out = repo.fz(&["run", "--ci"]).stdout;
    assert!(out.contains("passed lint/a"), "{out}");
    assert!(!out.contains("weakens"), "{out}");
}

/// The base commit's tool may leave no report where the change's does: what else the run there
/// shows still counts.
#[test]
fn a_base_run_without_its_report_still_shows_its_pictures() {
    let repo = Repo::new(
        "[check.page]\nrun = [\"cp src/a.txt $FEARLEZZ_OUT/home.txt\", \"cat report.txt\"]\nstage = \"working\"\ntexts = \"home.txt\"\nfindings = \"eslint\"\n",
        &[("src/a.txt", OLD), ("report.txt", "")],
    );
    repo.branch("feat/x");
    repo.write("src/a.txt", "one\n");
    repo.write("report.txt", "[]\n");
    let out = repo.fz(&["run", "page"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let look = "look page: 1 changed";
    assert!(out.stdout.contains(look), "{}", out.stdout);
}

/// A run without its report that ran no tests either fails for that first, and still fails once
/// the tool may leave no report.
#[test]
fn a_missing_report_does_not_hide_that_no_test_ran() {
    let repo = printing("eslint", "");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    let with = |silent: bool| {
        let rest = format!(
            "inputs = [\"src/**\"]\ntests = {{ count = '(\\d+) passed' }}\n\
             findings = {{ read = \"eslint\", silent = {silent} }}"
        );
        repo.write(
            "fearlezz.toml",
            &config
                .replace("cat report.txt", "echo '0 passed' >&2")
                .replace("findings = \"eslint\"", &rest),
        );
    };
    let none = "fail lint: it ran no tests, so it proves nothing";
    with(false);
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stdout.contains(none), "{}", out.stdout);
    assert!(
        out.stdout.contains("left no findings report"),
        "{}",
        out.stdout
    );
    with(true);
    let stands = repo.fz(&[]).stdout;
    assert!(stands.contains("lint failed"), "{stands}");
    let out = repo.fz(&["run", "lint"]);
    assert!(!out.ok && out.stdout.contains(none), "{}", out.stdout);
}

/// A pass that does not say its tool left a report may stand on none. The inputs are the same,
/// so what a person said of its pictures holds, and a check whose tool may be silent stands.
#[test]
fn a_stored_pass_that_may_have_had_no_report_runs_once_more() {
    let before = |result: &mut serde_json::Value| {
        result.as_object_mut().unwrap().remove("report");
    };
    for (read, report, again) in [
        ("eslint", "[]", true),
        ("sarif", "", false),
        ("yamllint", "", false),
    ] {
        let repo = printing(read, report);
        assert!(repo.fz(&["run", "lint"]).ok);
        edit_stored(&repo, before);
        let plan = repo.fz(&["--plan"]);
        let fresh = plan.stdout.contains("needs a fresh run");
        assert_eq!(fresh, again, "{read}: {}", plan.stdout);
        let out = repo.fz(&["run", "lint"]);
        assert!(out.ok, "{read}: {}", out.stdout);
        assert_eq!(
            !out.stdout.contains("1 reused"),
            again,
            "{read}: {}",
            out.stdout
        );
        let out = repo.fz(&["run", "lint"]);
        assert!(out.stdout.contains("1 reused"), "{read}: {}", out.stdout);
    }
}

/// Whether silence is allowed is no input of the check, so neither what it said under the other
/// answer counts nor is the check called unstable for both.
#[test]
fn allowing_silence_or_no_longer_starts_the_check_over() {
    let repo = printing("sarif", "");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    let say = |silent: bool| {
        let findings = format!(
            "inputs = [\"src/**\", \"report.txt\"]\nfindings = {{ read = \"sarif\", silent = {silent} }}"
        );
        repo.write(
            "fearlezz.toml",
            &config.replace("findings = \"sarif\"", &findings),
        );
    };
    let run = |silent: bool| {
        say(silent);
        let out = repo.fz(&["run", "lint"]);
        assert_eq!(out.ok, silent, "{}\n{}", out.stdout, out.stderr);
        let all = format!("{}{}", out.stdout, repo.fz(&["--plan"]).stdout);
        assert!(!all.contains("unstable"), "{all}");
        out.stdout.contains("1 reused")
    };
    assert!(!run(true));
    assert!(!run(false));
    // Nothing is left to fix, so where the work stands no longer says so.
    let stands = || repo.fz(&[]).stdout;
    assert!(stands().contains("lint failed"), "{}", stands());
    say(true);
    assert!(!stands().contains("fail"), "{}", stands());
    assert!(!stands().contains("fix lint"), "{}", stands());
    assert!(run(true));
}

/// A run that failed for more than its missing report still counts once silence is allowed.
#[test]
fn a_failure_with_another_cause_than_the_missing_report_is_not_forgotten() {
    let repo = printing("sarif", "");
    let config = std::fs::read_to_string(repo.path("fearlezz.toml")).unwrap();
    // What the runner says is no input, as with a flaky test.
    let said = tempfile::NamedTempFile::new().unwrap();
    let env = [("SAID", said.path().to_str().unwrap())];
    let run = |silent: bool, says: &str| {
        std::fs::write(said.path(), says).unwrap();
        let rest = format!(
            "inputs = [\"src/**\"]\nenv = [\"SAID\"]\n\
             tests = {{ count = '(\\d+) passed', failed = '(?m)^failed: (.+)$' }}\n\
             findings = {{ read = \"jsonl\", silent = {silent} }}"
        );
        repo.write(
            "fearlezz.toml",
            &config
                .replace("cat report.txt", "cat \"$SAID\"")
                .replace("findings = \"sarif\"", &rest),
        );
        repo.fz_env(&["run", "lint"], &env)
    };
    let out = run(true, "1 passed\n");
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let out = run(false, "1 passed\nfailed: adds\n");
    assert!(!out.ok, "{}", out.stdout);
    let out = run(true, "1 passed\n");
    assert!(!out.stdout.contains("1 reused"), "{}", out.stdout);
    assert!(out.stdout.contains("unstable lint"), "{}", out.stdout);
}

/// Some tools say nothing when they found nothing.
#[test]
fn a_tool_that_leaves_no_report_still_passes() {
    let out = reporting("rm \"$FEARLEZZ_OUT/findings.jsonl\"", "\"jsonl\"").fz(&["run", "lint"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

/// Told to write its report to a file, a tool prints only words for people, so without the
/// file it left no report.
#[test]
fn the_words_of_a_tool_that_wrote_no_sarif_file_are_no_report() {
    let ran = |run: &str| {
        let config =
            format!("[check.lint]\nrun = '''{run}'''\nstage = \"working\"\nfindings = \"sarif\"\n");
        let repo = Repo::new(&config, &[("src/a.txt", OLD)]);
        repo.branch("feat/x");
        repo.fz(&["run", "--stage", "working", "--no-run"]);
        repo.write("src/a.txt", &format!("{OLD}five\n"));
        repo.fz(&["run", "lint"])
    };
    let out = ran("echo No files to lint; : \"$FEARLEZZ_OUT/findings.sarif\"");
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let out = ran("echo oops > \"$FEARLEZZ_OUT/findings.sarif\"");
    assert!(!out.ok, "{}", out.stdout);
}
