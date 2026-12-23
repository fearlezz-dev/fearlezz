//! Findings: a check reports problems at file and line; only the lines a change touched count.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::{Repo, executable};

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
