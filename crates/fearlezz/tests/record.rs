//! Recording an app's window: a `record` table on a check, and a still on request. Recording
//! itself needs macOS with Screen Recording; these tests turn the recorder off
//! (`FEARLEZZ_RECORDER=off`) so they say the same on every machine.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::Repo;

const CONFIG: &str = r#"
[check.app-look]
run = "echo ran > .runs/app-look"
stage = "look"
inputs = ["app/**"]
record = { film = "home", seconds = 2 }

[check.unit]
run = "true"
stage = "working"
inputs = ["app/**"]
"#;

const OFF: (&str, &str) = ("FEARLEZZ_RECORDER", "off");

fn repo() -> Repo {
    let repo = Repo::new(
        CONFIG,
        &[(".gitignore", ".runs/\n"), ("app/main.txt", "v1")],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/change");
    repo.write("app/main.txt", "v2");
    repo
}

/// The window it could not record here may show the change.
#[test]
fn a_missing_test_is_not_told_while_a_recording_did_not_run() {
    let tests =
        "\n[check.tests]\nrun = \"true\"\nstage = \"working\"\ntest_files = [\"tests/**\"]\n";
    let repo = Repo::new(
        &format!("{CONFIG}{tests}"),
        &[(".gitignore", ".runs/\n"), ("tests/old.sh", "true\n")],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/change");
    repo.write("app/more.sh", "true\n");
    repo.commit("feat: more");
    let out = repo.fz_env(&["run", "--ci"], &[OFF]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("`app-look` did not run"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("no test shows"), "{}", out.stdout);
}

#[test]
fn ci_does_not_run_a_check_that_cannot_record_there_and_says_so() {
    let repo = repo();
    repo.commit("change");
    let summary = repo.path(".runs/summary.md");
    let to = ("GITHUB_STEP_SUMMARY", summary.to_str().unwrap());
    let out = repo.fz_env(&["run", "--ci"], &[OFF, to]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let text = std::fs::read_to_string(&summary).unwrap();
    for said in [&out.stdout, &text] {
        assert!(said.contains("What this proof does not show"), "{said}");
        assert!(said.contains("`app-look` did not run"), "{said}");
    }
    assert!(
        out.stdout.contains("not run app-look: the recorder is off"),
        "{}",
        out.stdout
    );
    assert!(
        !repo.path(".runs/app-look").exists(),
        "its command never ran"
    );
    assert!(out.stdout.contains("1 not run"), "{}", out.stdout);
}

#[test]
fn locally_a_check_that_cannot_record_fails_with_the_one_time_fix() {
    let repo = repo();
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz_env(&["run"], &[OFF]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("fail app-look: the recorder is off"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("  fix: "), "{}", out.stdout);
    assert!(
        !repo.path(".runs/app-look").exists(),
        "its command never ran"
    );
    // Nothing is stored, so once recording works the check is not called unstable.
    let again = repo.fz_env(&["run"], &[OFF]);
    assert!(!again.stdout.contains("unstable"), "{}", again.stdout);
    assert!(
        again.last_line().contains("permission") && again.last_line().contains("fearlezz run"),
        "{}",
        again.stdout
    );
    let status = repo.fz(&[]);
    assert!(
        status.last_line().contains("app-look"),
        "it is still needed: {}",
        status.stdout
    );
}

#[test]
fn a_still_on_request_says_what_to_fix_when_nothing_can_record() {
    let repo = repo();
    let out = repo.fz_env(&["--still", "Demo"], &[OFF]);
    assert!(!out.ok);
    assert!(out.stderr.contains("the recorder is off"), "{}", out.stderr);
}

#[test]
fn a_record_names_a_still_or_a_film() {
    let repo = Repo::new(
        "[check.look]\nrun = \"true\"\nstage = \"look\"\nrecord = { window = \"Demo\" }\n",
        &[],
    );
    let out = repo.fz(&[]);
    assert!(!out.ok);
    assert!(
        out.stderr.contains("record: name a still, a film or both"),
        "{}",
        out.stderr
    );
}

#[test]
fn recording_less_weakens_the_proof() {
    let repo = repo();
    repo.write(
        "fearlezz.toml",
        &format!(
            "{}\n[settings.skill]\nagents = []\n\n[settings.hooks]\nagents = []\n",
            CONFIG.replace(
                "record = { film = \"home\", seconds = 2 }",
                "record = { still = \"home\", seconds = 1, wait = 600 }"
            )
        ),
    );
    repo.commit("change");
    let out = repo.fz_env(&["run", "--ci"], &[OFF]);
    assert!(!out.ok, "{}", out.stdout);
    for how in [
        "it no longer records the film home",
        "it records for less time (2 s, now 1 s)",
        "it waits longer for its window (300 s, now 600 s)",
    ] {
        assert!(out.stdout.contains(how), "{how}: {}", out.stdout);
    }
}

#[test]
fn recording_another_window_for_a_set_time_and_cutting_more_weakens_the_proof() {
    let base = CONFIG.replace(
        "record = { film = \"home\", seconds = 2 }",
        "record = { film = \"home\" }",
    );
    let repo = Repo::new(&base, &[(".gitignore", ".runs/\n"), ("app/main.txt", "v1")]);
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/change");
    repo.write(
        "fearlezz.toml",
        &format!(
            "{}\n[settings.skill]\nagents = []\n\n[settings.hooks]\nagents = []\n",
            base.replace(
                "record = { film = \"home\" }",
                "record = { film = \"home\", seconds = 5, window = \"Other\", crop_top = 28 }"
            )
        ),
    );
    repo.commit("change");
    let out = repo.fz_env(&["run", "--ci"], &[OFF]);
    assert!(!out.ok, "{}", out.stdout);
    for how in [
        "it records another window (the app its command starts, now Other)",
        "it records for less time (until its command ends, now 5 s)",
        "it cuts more from the top (0 points, now 28)",
    ] {
        assert!(out.stdout.contains(how), "{how}: {}", out.stdout);
    }
}

#[test]
fn an_empty_window_name_is_refused_since_it_would_match_any_window() {
    let repo = Repo::new(
        "[check.look]\nrun = \"true\"\nstage = \"look\"\nrecord = { film = \"app\", window = \" \" }\n",
        &[],
    );
    let out = repo.fz(&[]);
    assert!(!out.ok);
    assert!(
        out.stderr.contains("record: window names no window"),
        "{}",
        out.stderr
    );
}

#[test]
fn dropping_the_record_of_a_check_weakens_the_proof() {
    let repo = repo();
    repo.write(
        "fearlezz.toml",
        &format!(
            "{}\n[settings.skill]\nagents = []\n\n[settings.hooks]\nagents = []\n",
            CONFIG.replace("record = { film = \"home\", seconds = 2 }\n", "")
        ),
    );
    repo.commit("change");
    let out = repo.fz_env(&["run", "--ci"], &[OFF]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("it no longer records its app's window"),
        "{}",
        out.stdout
    );
}

/// The screen this machine can never have: a Linux display on a Mac, the iOS simulator
/// elsewhere; with what it needs, and the OS as a platform's `os` and as people write it.
const ELSEWHERE: (&str, &str, &str, &str) = if cfg!(target_os = "macos") {
    ("linux", "needs Linux", "linux", "Linux")
} else {
    ("ios", "needs macOS", "macos", "macOS")
};

#[test]
fn locally_a_screen_this_machine_never_has_is_left_to_ci() {
    let (screen, needs, platform_os, os) = ELSEWHERE;
    // No record: needing the screen is enough.
    let repo = Repo::new(
        &format!(
            "[check.app-look]\nrun = \"echo ran > .runs/app-look\"\nstage = \"look\"\n\
             needs = [\"{screen}\"]\n"
        ),
        &[(".gitignore", ".runs/\n")],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    repo.branch("feat/change");
    repo.write("app.txt", "v2");
    repo.fz(&["run", "--stage", "look", "--no-run"]);
    let out = repo.fz(&["run"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains(&format!("left to CI app-look: {needs}")),
        "{}",
        out.stdout
    );
    assert!(
        !repo.path(".runs/app-look").exists(),
        "its command never ran"
    );
    // CI that runs it on a machine without the screen has not proven it.
    let ci = repo.fz(&["run", "--ci"]);
    assert!(!ci.ok, "{}", ci.stdout);
    assert!(
        ci.stdout
            .contains(&format!("check `app-look` on {os} did not run")),
        "{}",
        ci.stdout
    );
    assert!(
        ci.stdout.contains(&format!(
            "fix: add a [platform.<name>] with os = \"{platform_os}\""
        )),
        "{}",
        ci.stdout
    );
}

#[test]
fn a_check_that_needs_a_screen_runs_on_the_platforms_of_its_os() {
    let (screen, _, os, _) = ELSEWHERE;
    let repo = Repo::new(
        &format!(
            "[platform.anywhere]\nruns-on = \"ubuntu-latest\"\ndefault = true\n\n\
             [platform.screen]\nruns-on = \"some-runner\"\nos = \"{os}\"\n\n\
             [check.unit]\nrun = \"true\"\nstage = \"working\"\n\n\
             [check.app-look]\nrun = \"true\"\nstage = \"look\"\nneeds = [\"{screen}\"]\n"
        ),
        &[],
    );
    let out = repo.fz(&["run", "--ci", "--plan"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let legs: serde_json::Value = serde_json::from_str(out.stdout.trim()).unwrap();
    let checks = |id: &str| {
        legs.as_array()
            .unwrap()
            .iter()
            .find(|l| l["leg"] == id)
            .map(|l| l["checks"].to_string())
            .unwrap_or_default()
    };
    assert!(checks("screen").contains("app-look"), "{legs}");
    assert!(!checks("anywhere").contains("app-look"), "{legs}");
}

#[test]
fn in_a_leg_a_screen_this_machine_never_has_fails() {
    let (screen, needs, _, os) = ELSEWHERE;
    let repo = Repo::new(
        &format!(
            "[platform.anywhere]\nruns-on = \"ubuntu-latest\"\ndefault = true\n\n\
             [check.app-look]\nrun = \"echo ran > .runs/app-look\"\nstage = \"look\"\n\
             needs = [\"{screen}\"]\n"
        ),
        &[(".gitignore", ".runs/\n")],
    );
    std::fs::create_dir_all(repo.path(".runs")).unwrap();
    let out = repo.fz(&["run", "--ci", "--leg", "anywhere"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains(&format!("fail app-look: {needs}")),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout
            .contains(&format!("fix: put it on a platform whose os is {os}")),
        "{}",
        out.stdout
    );
    assert!(
        !repo.path(".runs/app-look").exists(),
        "its command never ran"
    );
}

#[test]
fn a_check_needs_a_screen_fearlezz_knows() {
    let repo = Repo::new(
        "[check.look]\nrun = \"true\"\nstage = \"look\"\nneeds = [\"android\"]\n",
        &[],
    );
    let out = repo.fz(&[]);
    assert!(!out.ok);
    assert!(
        out.stderr.contains("android") && out.stderr.contains("linux"),
        "{}",
        out.stderr
    );
}

#[test]
fn a_check_refuses_what_its_screen_does_not_have() {
    for (keys, says) in [
        (
            "needs = [\"ios\"]\nrecord = { film = \"app\", crop_top = 28 }",
            "crop_top is only for a window",
        ),
        (
            "device = \"iPhone 17\"",
            "device is only for a check that needs = [\"ios\"]",
        ),
        (
            "display = \"1280x720\"",
            "display is only for a check that needs = [\"linux\"]",
        ),
        (
            "needs = [\"linux\"]\ndisplay = \"wide\"",
            "display = \"wide\" is not a width and height such as \"1280x720\"",
        ),
        ("needs = [\"ios\", \"linux\"]", "needs both ios and linux"),
    ] {
        let repo = Repo::new(
            &format!("[check.look]\nrun = \"true\"\nstage = \"look\"\n{keys}\n"),
            &[],
        );
        let out = repo.fz(&[]);
        assert!(!out.ok, "{keys}");
        assert!(out.stderr.contains(says), "{keys}: {}", out.stderr);
    }
}

#[test]
fn leaving_a_screen_weakens_the_proof() {
    let base = "[check.app-look]\nrun = \"true\"\nstage = \"look\"\nneeds = [\"linux\"]\n";
    let repo = Repo::new(base, &[]);
    repo.branch("feat/change");
    repo.write(
        "fearlezz.toml",
        "[check.app-look]\nrun = \"true\"\nstage = \"look\"\n\n\
         [settings.skill]\nagents = []\n\n[settings.hooks]\nagents = []\n",
    );
    repo.commit("change");
    let out = repo.fz_env(&["run", "--ci"], &[OFF]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("it runs on another screen (a Linux display, now this machine's screen)"),
        "{}",
        out.stdout
    );
}

/// The check's output in the proof bundle a run wrote with `--proof proof`, where the
/// recorder says what it wrote (`record: still home.png 320x200 in 0.12 s`).
fn recorder_log(repo: &Repo) -> String {
    std::fs::read_to_string(repo.path("proof/outputs/app-look.log")).unwrap()
}

/// Whether the one run of `app-look` lists its still.
#[cfg(target_os = "linux")]
fn app_lists(repo: &Repo) -> bool {
    let within = |dir: &std::path::Path| std::fs::read_dir(dir).into_iter().flatten().flatten();
    within(&repo.path(".git/fearlezz/results"))
        .flat_map(|key| within(&key.path()))
        .filter_map(|run| std::fs::read_to_string(run.path().join("proof.jsonl")).ok())
        .any(|said| said.contains(r#"{"kind":"still","file":"home.png","id":"home"}"#))
}

/// The one run of `app-look`, as its result is kept.
#[cfg(target_os = "linux")]
fn stored(repo: &Repo) -> serde_json::Value {
    let within = |dir: &std::path::Path| std::fs::read_dir(dir).into_iter().flatten().flatten();
    let result = within(&repo.path(".git/fearlezz/results"))
        .flat_map(|key| within(&key.path()))
        .find(|file| file.path().extension().is_some_and(|e| e == "json"))
        .unwrap();
    let result = std::fs::read(result.path()).unwrap();
    serde_json::from_slice(&result).unwrap()
}

/// A machine without the screen's tool skips a recording test; CI's runners have it, so
/// there a missing tool fails the test rather than letting it pass without proving anything.
fn skip_off_ci(why: &str) {
    assert!(
        std::env::var_os("CI").is_none(),
        "CI must prove this: {why}"
    );
    eprintln!("skipped: {why}");
}

/// How many seconds the recorder says making its screen took: leasing a simulator, which
/// boots a new one and cleans it.
fn made_in(log: &str) -> u64 {
    log.lines()
        .filter(|l| l.starts_with("record: on the simulator "))
        .filter_map(|l| {
            l.strip_suffix(" s")?
                .rsplit(' ')
                .next()?
                .parse::<u64>()
                .ok()
        })
        .sum()
}

/// The size of the still `home.png` the recorder says it wrote.
fn still_size(log: &str) -> (u32, u32) {
    log.lines()
        .find_map(|l| l.trim().strip_prefix("record: still home.png "))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|wh| wh.split_once('x'))
        .map_or_else(
            || panic!("a still: {log}"),
            |(w, h)| (w.parse().unwrap(), h.parse().unwrap()),
        )
}

/// Under a Linux display Fearlezz starts itself (Xvfb), the first window that appears is
/// recorded, still and film, without any screen of the developer's. The window comes from
/// this test binary run again as a tiny X client ([`x_client`]).
#[cfg(target_os = "linux")]
#[test]
fn a_linux_display_records_the_window_that_appears() {
    if std::process::Command::new("Xvfb")
        .arg("-help")
        .output()
        .is_err()
    {
        skip_off_ci("no Xvfb on this machine");
        return;
    }
    let me = std::env::current_exe().unwrap();
    let repo = Repo::new(
        &format!(
            "[check.app-look]\nrun = \"FZ_X_CLIENT=6 '{}' --ignored --exact x_client\"\n\
             stage = \"look\"\nneeds = [\"linux\"]\ndisplay = \"640x480\"\nrecord = {{ still = \"home\", film = \"home\" }}\n",
            me.display()
        ),
        &[],
    );
    let out = repo.fz(&["run", "--ci", "--proof", "proof"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let log = recorder_log(&repo);
    assert_eq!(still_size(&log), (320, 200), "the window, not the display");
    assert!(log.contains("record: film home.mp4 of "), "{log}");
}

/// A check that needs a Linux display gets one in `DISPLAY` without recording it: the X
/// client connects there or fails.
#[cfg(target_os = "linux")]
#[test]
fn a_check_that_needs_a_linux_display_gets_one_without_recording() {
    if std::process::Command::new("Xvfb")
        .arg("-help")
        .output()
        .is_err()
    {
        skip_off_ci("no Xvfb on this machine");
        return;
    }
    let me = std::env::current_exe().unwrap();
    let repo = Repo::new(
        &format!(
            "[check.app]\nrun = \"FZ_X_CLIENT=1 '{}' --ignored --exact x_client\"\n\
             stage = \"working\"\nneeds = [\"linux\"]\n",
            me.display()
        ),
        &[],
    );
    let out = repo.fz(&["run", "--ci"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
}

/// A window larger than the display and placed across its edge, odd sized: X reads only
/// what is on the display, so the rest is black, and the still keeps the window's size.
#[cfg(target_os = "linux")]
#[test]
fn a_linux_display_records_a_window_larger_than_it_and_off_its_edge() {
    if std::process::Command::new("Xvfb")
        .arg("-help")
        .output()
        .is_err()
    {
        skip_off_ci("no Xvfb on this machine");
        return;
    }
    let me = std::env::current_exe().unwrap();
    let repo = Repo::new(
        &format!(
            "[check.app-look]\nrun = \"FZ_X_CLIENT=6,701,501,-5,-7 '{}' --ignored --exact x_client\"\n\
             stage = \"look\"\nneeds = [\"linux\"]\ndisplay = \"640x480\"\nrecord = {{ still = \"home\", film = \"home\" }}\n",
            me.display()
        ),
        &[],
    );
    let out = repo.fz(&["run", "--ci", "--proof", "proof"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let log = recorder_log(&repo);
    assert_eq!(still_size(&log), (701, 501), "{log}");
    assert!(log.contains("record: film home.mp4 of "), "{log}");
}

/// An old finding explains the failing exit of the command that reported it, never a recording
/// that failed or a command that ended so for something else. What was recorded is listed.
#[cfg(target_os = "linux")]
#[test]
fn a_finding_excuses_its_tools_exit_but_no_failed_recording() {
    if std::process::Command::new("Xvfb")
        .arg("-help")
        .output()
        .is_err()
    {
        skip_off_ci("no Xvfb on this machine");
        return;
    }
    let me = std::env::current_exe().unwrap();
    let app = format!(
        "FZ_X_CLIENT=2 '{}' --ignored --exact x_client",
        me.display()
    );
    let lint = r#"echo '{"file":"app/main.txt","line":1,"level":"flag","message":"old"}' > "$FEARLEZZ_OUT/findings.jsonl""#;
    let unread = r#"echo broken >> "$FEARLEZZ_OUT/findings.jsonl""#;
    // How its `fail` line goes on, none when it passes, and whether the still is listed.
    for (steps, fails, listed) in [
        // The tool that records its app reports the finding too, and ends so for it.
        (vec![format!("{app}; {lint}; exit 1")], None, true),
        // The finding is of an earlier step, or of a command joined before the one that failed.
        (
            vec![lint.to_string(), format!("{app}; exit 1")],
            Some(" (exit 1)"),
            true,
        ),
        (
            vec![format!("{app}; {lint} && sh -c 'exit 1'")],
            Some(" (exit 1)"),
            true,
        ),
        // No window ever appeared, so there is no picture the finding could stand beside.
        (
            vec![format!("{lint}; exit 1")],
            Some(": its recording failed"),
            false,
        ),
        // The tool ended well, so it did not crash, also when an earlier step reported it.
        (
            vec![lint.to_string(), "true".into()],
            Some(": its recording failed"),
            false,
        ),
        (vec!["true".into()], Some(": its recording failed"), false),
        (
            vec![lint.to_string()],
            Some(": its recording failed"),
            false,
        ),
        // Another reason beside it is still told.
        (
            vec![format!("{lint}; exit 2")],
            Some(": its tool ended with exit code 2"),
            false,
        ),
        (
            vec![format!("{lint}; {unread}")],
            Some(": findings.jsonl line 2: "),
            false,
        ),
        (
            vec![format!(
                "{lint}; echo broken > \"$FEARLEZZ_OUT/proof.jsonl\"; exit 1"
            )],
            Some(": proof.jsonl line 1: "),
            false,
        ),
    ] {
        let repo = Repo::new(
            &format!(
                "[check.app-look]\nrun = {}\nstage = \"look\"\nneeds = [\"linux\"]\n\
                 display = \"640x480\"\nrecord = {{ still = \"home\" }}\nfindings = \"jsonl\"\n",
                toml::Value::from(steps.clone())
            ),
            &[("app/main.txt", "v1")],
        );
        let out = repo.fz(&["run", "--ci", "--proof", "proof"]);
        let log = recorder_log(&repo);
        let passes = fails.is_none();
        assert_eq!(out.ok, passes, "{steps:?}\n{}\n{log}", out.stdout);
        assert_eq!(log.contains("record: still home.png "), listed, "{log}");
        assert_eq!(app_lists(&repo), listed, "{steps:?}\n{log}");
        let told = out.stdout.lines().find(|l| l.starts_with("fail app-look"));
        match fails {
            Some(why) => {
                let start = format!("fail app-look{why}");
                assert!(told.unwrap().starts_with(&start), "{start}\n{}", out.stdout);
            }
            None => assert_eq!(told, None),
        }
        // An older Fearlezz that shares the results skips one whose reason it does not know, and
        // would reuse an earlier pass over this failure.
        if fails.is_some_and(|why| why.contains("its recording failed")) {
            let code = i32::from(steps[0].ends_with("exit 1"));
            let kept = stored(&repo);
            assert_eq!(kept["why"], serde_json::json!({ "exit": code }));
            assert_eq!(kept["cause"], "recording");
            assert!(
                out.stdout.contains("fix what the `record:` lines"),
                "{}",
                out.stdout
            );
        }
        // Advice about the findings only where they are the matter.
        let apart = log.contains("a check of its own");
        assert_eq!(apart, !passes && listed, "{steps:?}\n{log}");
        let exits = out.stdout.contains("exits = [");
        let crashed = fails.is_some_and(|why| why.contains("exit code 2"));
        assert_eq!(exits, crashed, "{}", out.stdout);
        // A pass says its recording was judged, so it is kept; the first run here also reads the
        // proof the one above wrote.
        for reused in ["0 reused", "1 reused"].iter().filter(|_| passes) {
            let again = repo.fz(&["run", "app-look"]).stdout;
            assert!(again.contains(reused), "{reused}\n{again}");
        }
    }
}

/// Not a test: run by the Linux display tests with `FZ_X_CLIENT=<seconds>` (a 320x200
/// window at the corner) or `<seconds>,<width>,<height>,<x>,<y>`, it shows a window on
/// `DISPLAY` for that long.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "an X client the Linux display test starts"]
fn x_client() {
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{ConnectionExt as _, CreateWindowAux, WindowClass};
    // "<seconds>" or "<seconds>,<width>,<height>,<x>,<y>".
    let Some(spec) = std::env::var("FZ_X_CLIENT").ok() else {
        return;
    };
    let n: Vec<i32> = spec.split(',').map(|p| p.parse().unwrap()).collect();
    let (seconds, width, height, x, y) = match n[..] {
        [s] => (s, 320, 200, 0, 0),
        [s, w, h, x, y] => (s, w, h, x, y),
        _ => panic!("FZ_X_CLIENT={spec}"),
    };
    let (conn, screen) = x11rb::connect(None).unwrap();
    let root = conn.setup().roots[screen].clone();
    let id = conn.generate_id().unwrap();
    conn.create_window(
        root.root_depth,
        id,
        root.root,
        i16::try_from(x).unwrap(),
        i16::try_from(y).unwrap(),
        u16::try_from(width).unwrap(),
        u16::try_from(height).unwrap(),
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new().background_pixel(0x00_33_99_ff),
    )
    .unwrap();
    conn.map_window(id).unwrap();
    conn.flush().unwrap();
    std::thread::sleep(std::time::Duration::from_secs(
        u64::try_from(seconds).unwrap(),
    ));
}

/// Whether this Mac has an iOS simulator runtime, not only simctl: Xcode can be there without
/// one.
fn has_ios_simulator() -> bool {
    std::process::Command::new("/usr/bin/xcrun")
        .args(["simctl", "list", "runtimes"])
        .output()
        .is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains("iOS"))
}

/// The tests that lease an iOS simulator take turns, as one Fearlezz run proves its checks
/// one at a time: run at once on a fresh CI runner, each made and cold booted a simulator of
/// its own, and neither booted within its 5 minutes.
fn one_simulator_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// On the iOS simulator Fearlezz leases, the app the command launches is recorded.
#[cfg(target_os = "macos")]
#[test]
fn an_ios_simulator_records_the_app_the_command_launches() {
    if !has_ios_simulator() {
        skip_off_ci("no iOS simulator on this machine");
        return;
    }
    let _turn = one_simulator_at_a_time();
    let repo = Repo::new(
        "[check.app-look]\n\
         run = \"/usr/bin/xcrun simctl launch \\\"$FEARLEZZ_DEVICE\\\" com.apple.Preferences && sleep 3\"\n\
         stage = \"look\"\nneeds = [\"ios\"]\nrecord = { still = \"home\", film = \"home\" }\n",
        &[],
    );
    let out = repo.fz(&["run", "--ci", "--proof", "proof"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let log = recorder_log(&repo);
    let (w, h) = still_size(&log);
    assert!(h > w && w > 300, "a phone's screen: {w}x{h}");
    assert!(log.contains("record: film home.mp4 of "), "{log}");
}

/// A check that records is stopped at its `timeout` like any other, even while the recorder
/// still waits for a window: on a screen of Fearlezz's own, so no window of the developer's
/// counts.
#[test]
fn a_recording_check_over_its_budget_is_stopped_and_fails() {
    let (screen, have) = if cfg!(target_os = "macos") {
        ("ios", has_ios_simulator())
    } else {
        let have = std::process::Command::new("Xvfb")
            .arg("-help")
            .output()
            .is_ok();
        ("linux", have)
    };
    if !have {
        skip_off_ci("no screen of Fearlezz's own on this machine");
        return;
    }
    let _turn = one_simulator_at_a_time();
    let repo = Repo::new(
        &format!(
            "[check.app-look]\nrun = \"sleep 120\"\nstage = \"look\"\nneeds = [\"{screen}\"]\n\
             timeout = \"2s\"\nrecord = {{ film = \"home\", wait = 120 }}\n"
        ),
        &[],
    );
    let clock = std::time::Instant::now();
    let out = repo.fz(&["run", "--ci", "--proof", "proof"]);
    assert!(!out.ok, "{}", out.stdout);
    // A screen that had to be made first (a new simulator boots) is not the wait.
    let made = made_in(&recorder_log(&repo));
    assert!(
        clock.elapsed().as_secs() < 100 + made,
        "it waited for the window"
    );
    assert!(
        out.stdout.contains("exceeded its 2s budget"),
        "{}\n{}",
        out.stdout,
        recorder_log(&repo)
    );
}

/// A simulator whose own launchd stops answering, as a loaded Mac makes it, still has its
/// recording check stopped at its budget: watching for the app reads this Mac's processes
/// rather than asking inside the device. The command stalls the device's launchd itself, so
/// the device is cleaned and ready first.
#[cfg(target_os = "macos")]
#[test]
fn an_ios_simulator_that_stalls_still_has_its_recording_stopped_at_its_budget() {
    /// Lets the simulator's launchd go on, also when the test fails, by the device the
    /// command wrote down: only that one, since another run of this test may hold another
    /// stalled.
    struct Resume(String);
    impl Drop for Resume {
        fn drop(&mut self) {
            drop(
                std::process::Command::new("/bin/sh")
                    .args(["-c", &self.0])
                    .status(),
            );
        }
    }
    if !has_ios_simulator() {
        skip_off_ci("no iOS simulator on this machine");
        return;
    }
    let _turn = one_simulator_at_a_time();
    let marks = tempfile::tempdir().unwrap();
    let device = marks.path().join("device");
    let device = device.display();
    let go_on = format!(
        "d=$(cat \"{device}\" 2>/dev/null) && [ -n \"$d\" ] && \
         /usr/bin/pkill -CONT -f \"launchd_sim .*/Devices/$d/\""
    );
    let resume = Resume(go_on.clone());
    // A test killed before it unwinds (an interrupt, a budget) has it go on too: a job of a
    // shell in a process group of its own, so what stops the test leaves it. Not before the
    // simulator calls the stall would hold (twice simctl's 2 minutes), or it would end the
    // stall the test is about.
    let watchdog = std::os::unix::process::CommandExt::process_group(
        std::process::Command::new("/bin/sh")
            .args(["-c", &format!("(sleep 300; {go_on}) &")])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null()),
        0,
    )
    .status();
    assert!(watchdog.is_ok_and(|s| s.success()));
    let repo = Repo::new(
        &format!(
            "[check.app-look]\n\
             run = 'echo \"$FEARLEZZ_DEVICE\" > \"{device}\"; \
             /usr/bin/pkill -STOP -f \"launchd_sim .*/Devices/$FEARLEZZ_DEVICE/\"; sleep 120'\n\
             stage = \"look\"\nneeds = [\"ios\"]\ntimeout = \"2s\"\n\
             record = {{ film = \"home\", wait = 120 }}\n"
        ),
        &[],
    );
    let clock = std::time::Instant::now();
    let out = repo.fz(&["run", "--ci", "--proof", "proof"]);
    let took = clock.elapsed().as_secs();
    drop(resume);
    assert!(!out.ok, "{}", out.stdout);
    let log = recorder_log(&repo);
    assert!(
        took < 100 + made_in(&log),
        "it waited on the stalled simulator for {took} s\n{log}"
    );
    assert!(
        out.stdout.contains("exceeded its 2s budget"),
        "{}\n{log}",
        out.stdout
    );
}
