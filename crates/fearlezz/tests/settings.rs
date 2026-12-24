//! Shared settings: pieces carry tool settings, Fearlezz writes the tools' own files, and the
//! settings check fails when a file drifts.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;
#[path = "../src/shipped.rs"]
mod shipped;

use common::{Repo, executable, reading};

const WORKSPACE: &str = "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n";
const MEMBER: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\n";

/// A piece with lint settings, used by the project, which overrides one level.
const PIECE: &str = r#"
[settings.cargo-lints.clippy]
pedantic = { level = "warn", priority = -1 }
unwrap_used = "deny"
"#;

fn workspace(project: &str) -> Repo {
    Repo::new(
        project,
        &[
            ("Cargo.toml", WORKSPACE),
            ("crates/app/Cargo.toml", MEMBER),
            ("base.toml", PIECE),
        ],
    )
}

const PROJECT: &str =
    "use = [\"./base.toml\"]\n\n[settings.cargo-lints.clippy]\nunwrap_used = \"warn\"\n";

#[test]
fn sync_writes_the_lints_and_members_inherit_them() {
    let repo = workspace(PROJECT);
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    assert!(out.stdout.contains("wrote Cargo.toml"), "{}", out.stdout);
    assert!(
        out.stdout.contains("wrote crates/app/Cargo.toml"),
        "{}",
        out.stdout
    );

    let root = std::fs::read_to_string(repo.path("Cargo.toml")).unwrap();
    assert!(root.starts_with(WORKSPACE), "{root}");
    assert!(root.contains("# Managed by Fearlezz"), "{root}");
    assert!(root.contains("[workspace.lints.clippy]"), "{root}");
    // The project's override wins over the piece, field by field.
    assert!(root.contains("unwrap_used = \"warn\""), "{root}");
    assert!(
        root.contains("pedantic = { level = \"warn\", priority = -1 }"),
        "{root}"
    );
    let member = std::fs::read_to_string(repo.path("crates/app/Cargo.toml")).unwrap();
    assert_eq!(member, format!("{MEMBER}\n[lints]\nworkspace = true\n"));

    assert!(
        repo.fz(&["setup", "sync"])
            .stdout
            .starts_with("settings already in sync\n")
    );
}

#[test]
fn the_settings_check_fails_on_drift_and_sync_fixes_it() {
    let repo = workspace(PROJECT);
    repo.fz(&["setup", "sync"]);
    repo.commit("synced");
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    let synced = std::fs::read_to_string(repo.path("Cargo.toml")).unwrap();
    repo.write("Cargo.toml", &synced.replace("\"warn\"\n", "\"allow\"\n"));

    let out = repo.fz(&["run", "settings"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("gate Cargo.toml:1  settings  differs from the settings in fearlezz.toml"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("fix: fearlezz setup sync"),
        "{}",
        out.stdout
    );

    repo.fz(&["setup", "sync"]);
    assert!(repo.fz(&["run", "settings"]).ok);
}

#[test]
fn the_settings_check_can_be_turned_off() {
    let repo = workspace(&format!("{PROJECT}\n[check.settings]\noff = true\n"));
    let out = repo.fz(&["run", "settings"]);
    assert!(!out.ok);
    assert!(
        out.stderr.contains("no check \"settings\""),
        "{}",
        out.stderr
    );
}

#[test]
fn dart_analysis_options_are_written_whole() {
    let config = r#"
[settings.dart-analysis]
include = "package:lints/recommended.yaml"

[settings.dart-analysis.linter.rules]
prefer_const_constructors = true
"#;
    let repo = Repo::new(config, &[]);
    assert!(repo.fz(&["setup", "sync"]).ok);
    assert_eq!(
        std::fs::read_to_string(repo.path("analysis_options.yaml")).unwrap(),
        "# Managed by Fearlezz from [settings] in fearlezz.toml; change it there.\n\
         include: \"package:lints/recommended.yaml\"\n\
         linter:\n  rules:\n    prefer_const_constructors: true\n"
    );
}

#[test]
fn a_missing_settings_file_is_named_as_missing() {
    let config = "[settings.claude.permissions]\nallow = [\"Bash(ls)\"]\n";
    let repo = Repo::new(config, &[("src/a.txt", "a\n")]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    let out = repo.fz(&["run", "settings"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains(".claude/settings.json is missing; the settings in fearlezz.toml write it"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("fix: fearlezz setup sync"),
        "{}",
        out.stdout
    );
    assert!(
        !out.stdout.contains("not files from the repository root"),
        "{}",
        out.stdout
    );
}

#[test]
fn rust_lints_without_a_cargo_manifest_are_a_finding_not_an_error() {
    let config = reading("[lints.clippy]\nunwrap_used = \"gate\"\n");
    let repo = Repo::new(&config, &[("src/a.txt", "a\n")]);
    let sync = repo.fz(&["setup", "sync"]);
    assert!(sync.ok, "{}\n{}", sync.stdout, sync.stderr);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    let out = repo.fz(&["run", "settings"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stderr.is_empty(), "{}", out.stderr);
    assert!(
        out.stdout
            .contains("no Cargo.toml to write the [lints.clippy] and [lints.rustc] rules into"),
        "{}",
        out.stdout
    );
}

#[test]
fn agent_permissions_merge_into_the_existing_settings() {
    let config = r#"
[settings.claude.permissions]
allow = ["Bash(cargo test:*)", "Bash(fearlezz:*)"]
"#;
    let existing = "{\n  \"hooks\": {\n    \"Stop\": []\n  }\n}\n";
    let repo = Repo::new(config, &[(".claude/settings.json", existing)]);
    assert!(repo.fz(&["setup", "sync"]).ok);
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(repo.path(".claude/settings.json")).unwrap())
            .unwrap();
    assert_eq!(written["hooks"]["Stop"], serde_json::json!([]));
    assert_eq!(
        written["permissions"]["allow"],
        serde_json::json!(["Bash(cargo test:*)", "Bash(fearlezz:*)"])
    );
}

#[test]
fn a_permission_list_the_settings_drop_leaves_the_agent_settings() {
    let config = r#"
[settings.claude.permissions]
allow = ["Bash(fearlezz:*)"]
"#;
    let existing = r#"{
  "permissions": {
    "allow": ["Bash(ls)"],
    "ask": ["Bash(curl:*)"]
  },
  "hooks": {
    "Stop": []
  }
}
"#;
    let repo = Repo::new(config, &[(".claude/settings.json", existing)]);
    assert!(repo.fz(&["setup", "sync"]).ok);
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(repo.path(".claude/settings.json")).unwrap())
            .unwrap();
    assert_eq!(
        written["permissions"],
        serde_json::json!({ "allow": ["Bash(fearlezz:*)"] })
    );
    assert_eq!(written["hooks"]["Stop"], serde_json::json!([]));
}

#[test]
fn agent_permissions_the_settings_never_name_stay() {
    let config = "[settings.claude]\nmodel = \"opus\"\n";
    let existing = "{\n  \"permissions\": {\n    \"allow\": [\"Bash(ls)\"]\n  }\n}\n";
    let repo = Repo::new(config, &[(".claude/settings.json", existing)]);
    assert!(repo.fz(&["setup", "sync"]).ok);
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(repo.path(".claude/settings.json")).unwrap())
            .unwrap();
    assert_eq!(
        written["permissions"],
        serde_json::json!({ "allow": ["Bash(ls)"] })
    );
}

#[test]
fn clippy_options_are_set_and_other_options_stay() {
    let config = "[settings.clippy]\nallow-unwrap-in-tests = true\n";
    let repo = Repo::new(
        config,
        &[("clippy.toml", "too-many-lines-threshold = 80\n")],
    );
    assert!(repo.fz(&["setup", "sync"]).ok);
    assert_eq!(
        std::fs::read_to_string(repo.path("clippy.toml")).unwrap(),
        "too-many-lines-threshold = 80\nallow-unwrap-in-tests = true\n"
    );
}

#[test]
fn the_agents_piece_writes_the_shared_permissions() {
    let repo = Repo::new("use = [\"agents\"]\n", &[]);
    assert!(repo.fz(&["setup", "sync"]).ok);
    let written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(repo.path(".claude/settings.json")).unwrap())
            .unwrap();
    let allow = written["permissions"]["allow"].as_array().unwrap();
    assert!(allow.contains(&serde_json::json!("Bash(fearlezz:*)")));
    assert_eq!(
        written["permissions"]["deny"],
        serde_json::json!(["Bash(rm:*)"])
    );
    // An ask rule outranks the agent's own judgement, so every such command would prompt.
    assert!(written["permissions"].get("ask").is_none(), "{written}");
}

/// The skill the binary embeds; a project receives this text.
const SHIPPED_SKILL: &str = include_str!("../../../skills/fearlezz/SKILL.md");
const CLAUDE_SKILL: &str = ".claude/skills/fearlezz/SKILL.md";
const AGENTS_SKILL: &str = ".agents/skills/fearlezz/SKILL.md";

#[test]
fn sync_writes_the_shipped_skill_for_every_agent() {
    let repo = Repo::with_skill("", &[]);
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    for path in [CLAUDE_SKILL, AGENTS_SKILL] {
        assert!(
            out.stdout.contains(&format!("wrote {path}")),
            "{}",
            out.stdout
        );
        let written = std::fs::read_to_string(repo.path(path)).unwrap();
        // The frontmatter stays first, or the agent does not see a skill.
        assert!(written.starts_with("---\nname: fearlezz\n"), "{written}");
        assert!(written.contains("fearlezz setup sync"), "{written}");
        let (_, body) = SHIPPED_SKILL.split_once("\n---\n").unwrap();
        assert!(written.ends_with(body), "{written}");
    }
    assert_eq!(
        out.last_line(),
        "next: commit the written files with the change"
    );
}

#[test]
fn a_project_without_the_skill_is_led_to_it() {
    let repo = Repo::with_skill("", &[]);
    let before = repo.fz(&[]);
    assert_eq!(
        before.last_line(),
        "next: write the agent skill for this Fearlezz version: fearlezz setup sync, then commit \
         it"
    );
    assert!(repo.fz(&["setup", "sync"]).ok);
    repo.commit("synced");
    let after = repo.fz(&[]);
    assert!(
        !after.stdout.contains("write the agent skill"),
        "{}",
        after.stdout
    );
}

#[test]
fn a_skill_that_differs_from_this_binary_is_drift() {
    let repo = Repo::with_skill("", &[]);
    repo.fz(&["setup", "sync"]);
    repo.commit("synced");
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    // What an older Fearlezz left behind, or a hand edit.
    repo.write(
        CLAUDE_SKILL,
        "---\nname: fearlezz\n---\n\nAn older skill.\n",
    );

    assert!(
        repo.fz(&[])
            .last_line()
            .starts_with("next: write the agent skill"),
    );
    let out = repo.fz(&["run", "settings"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains(&format!(
            "gate {CLAUDE_SKILL}:1  settings  differs from the skill this Fearlezz version ships"
        )),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("fix: fearlezz setup sync"),
        "{}",
        out.stdout
    );

    repo.fz(&["setup", "sync"]);
    assert!(repo.fz(&["run", "settings"]).ok);
}

#[test]
fn a_project_can_choose_which_agents_get_the_skill() {
    let repo = Repo::with_skill("[settings.skill]\nagents = [\"claude\"]\n", &[]);
    assert!(repo.fz(&["setup", "sync"]).ok);
    assert!(repo.path(CLAUDE_SKILL).exists());
    assert!(!repo.path(AGENTS_SKILL).exists());
}

#[test]
fn a_project_can_opt_out_of_the_skill() {
    let repo = Repo::with_skill(
        "[settings.skill]\nagents = []\n\n[settings.hooks]\nagents = []\n",
        &[],
    );
    let status = repo.fz(&[]);
    assert!(
        !status.stdout.contains("write the agent skill"),
        "{}",
        status.stdout
    );
    assert!(repo.fz(&["setup", "sync"]).ok);
    assert!(!repo.path(CLAUDE_SKILL).exists());
    assert!(!repo.path(AGENTS_SKILL).exists());
    // No skill or hooks to keep in line and no other settings: nothing for the check to do.
    let out = repo.fz(&["run", "settings"]);
    assert!(
        out.stderr.contains("no check \"settings\""),
        "{}",
        out.stderr
    );
}

#[test]
fn an_unknown_skill_agent_says_which_exist() {
    let repo = Repo::with_skill("[settings.skill]\nagents = [\"cluade\"]\n", &[]);
    let out = repo.fz(&["setup", "sync"]);
    assert!(!out.ok);
    assert!(
        out.stderr
            .contains("[settings.skill]: no agent \"cluade\"; agents are claude, agents"),
        "{}",
        out.stderr
    );
}

#[test]
fn settings_go_into_the_config_file_the_project_already_has() {
    let config = r#"
[lints.ruff]
E501 = "gate"

[lints.golangci]
errcheck = "gate"

[lints.biome]
"suspicious/noDebugger" = "gate"
"#;
    let pyproject = "[project]\nname = \"app\"\n\n[tool.ruff]\nline-length = 100\n";
    let repo = Repo::new(
        &reading(config),
        &[
            ("pyproject.toml", pyproject),
            (".golangci.yaml", "run:\n  timeout: 5m\n"),
            (
                "biome.jsonc",
                "{\n  // the project's own\n  \"files\": {}\n}\n",
            ),
        ],
    );
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    for shadow in ["ruff.toml", ".golangci.yml", "biome.json"] {
        assert!(!repo.path(shadow).exists(), "{shadow}: {}", out.stdout);
    }
    let py = std::fs::read_to_string(repo.path("pyproject.toml")).unwrap();
    assert!(py.contains("line-length = 100"), "{py}");
    assert!(py.contains("[tool.ruff.lint]\nselect = [\"E501\"]"), "{py}");
    let go = std::fs::read_to_string(repo.path(".golangci.yaml")).unwrap();
    assert!(go.contains("- \"errcheck\""), "{go}");
    let biome = std::fs::read_to_string(repo.path("biome.jsonc")).unwrap();
    assert!(biome.contains("\"noDebugger\": \"error\""), "{biome}");
    assert!(
        repo.fz(&["setup", "sync"])
            .stdout
            .starts_with("settings already in sync")
    );
}

#[test]
fn a_pyproject_without_a_ruff_table_gets_a_ruff_toml() {
    let repo = Repo::new(
        &reading("[lints.ruff]\nE501 = \"gate\"\n"),
        &[("pyproject.toml", "[project]\nname = \"app\"\n")],
    );
    assert!(repo.fz(&["setup", "sync"]).ok);
    assert!(repo.path("ruff.toml").exists());
    assert_eq!(
        std::fs::read_to_string(repo.path("pyproject.toml")).unwrap(),
        "[project]\nname = \"app\"\n"
    );
}

#[test]
fn every_cargo_project_gets_the_lints_and_the_settings_check_judges_each() {
    // Two separate Cargo projects and no Cargo.toml at the root, as an app with a native shell
    // and a sandbox has; one under no_proof is reference and left alone. A crate inside a
    // package that is no workspace is a project of its own, as Cargo builds it.
    let repo = Repo::new(
        "no_proof = [\"spikes/**\"]\n\n[settings.cargo-lints.clippy]\nunwrap_used = \"warn\"\n",
        &[
            ("shell/Cargo.toml", MEMBER),
            ("sandbox/Cargo.toml", MEMBER),
            ("sandbox/vendor/dep/Cargo.toml", MEMBER),
            ("spikes/old/Cargo.toml", MEMBER),
        ],
    );
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    for project in ["shell", "sandbox", "sandbox/vendor/dep"] {
        let text = std::fs::read_to_string(repo.path(&format!("{project}/Cargo.toml"))).unwrap();
        assert!(
            text.starts_with(MEMBER) && text.ends_with("[lints.clippy]\nunwrap_used = \"warn\"\n"),
            "{project}: {text}"
        );
    }
    let text = std::fs::read_to_string(repo.path("spikes/old/Cargo.toml")).unwrap();
    assert_eq!(text, MEMBER, "spikes/old");
    repo.commit("synced");
    assert!(repo.fz(&["run", "settings"]).ok);

    repo.write("sandbox/Cargo.toml", MEMBER);
    let out = repo.fz(&["run", "settings"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("gate sandbox/Cargo.toml:1  settings  differs"),
        "{}",
        out.stdout
    );
}

#[test]
fn workspace_members_are_found_the_way_cargo_finds_them() {
    let root = "[package]\nname = \"root\"\nversion = \"0.1.0\"\n\n[workspace]\nmembers = [\".\", \"crates/*\", \"tools/xtask-*\"]\nexclude = [\"crates/old\"]\n";
    let repo = Repo::new(
        "[settings.cargo-lints.clippy]\nunwrap_used = \"warn\"\n",
        &[
            ("Cargo.toml", root),
            ("crates/app/Cargo.toml", MEMBER),
            ("crates/old/Cargo.toml", MEMBER),
            ("tools/xtask-gen/Cargo.toml", MEMBER),
        ],
    );
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    let root = std::fs::read_to_string(repo.path("Cargo.toml")).unwrap();
    assert!(root.contains("[lints]\nworkspace = true"), "{root}");
    assert!(root.contains("[workspace.lints.clippy]"), "{root}");
    let inherits = format!("{MEMBER}\n[lints]\nworkspace = true\n");
    for member in ["crates/app", "tools/xtask-gen"] {
        let text = std::fs::read_to_string(repo.path(&format!("{member}/Cargo.toml"))).unwrap();
        assert_eq!(text, inherits, "{member}");
    }
    // Excluded from the workspace, it is a project of its own with its own lints.
    let old = std::fs::read_to_string(repo.path("crates/old/Cargo.toml")).unwrap();
    assert!(
        old.starts_with(MEMBER) && old.ends_with("[lints.clippy]\nunwrap_used = \"warn\"\n"),
        "{old}"
    );
    // Writing again changes nothing.
    assert!(
        repo.fz(&["setup", "sync"])
            .stdout
            .starts_with("settings already in sync")
    );
}

#[test]
fn a_file_that_cannot_be_read_is_never_written_over() {
    let repo = Repo::new("[settings.clippy]\nallow-unwrap-in-tests = true\n", &[]);
    let bytes = b"too-many-lines-threshold = 80\n# \xff\n";
    std::fs::write(repo.path("clippy.toml"), bytes).unwrap();
    let out = repo.fz(&["setup", "sync"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stderr.contains("reading clippy.toml"), "{}", out.stderr);
    assert_eq!(std::fs::read(repo.path("clippy.toml")).unwrap(), bytes);
}

#[test]
fn an_editorconfig_block_without_its_end_is_not_doubled() {
    let text = "root = true\n\n# Fearlezz: begin\n[*.kt]\nindent_size = 4\n\n[*.md]\ntrim_trailing_whitespace = false\n";
    let repo = Repo::new(
        &reading("[lints.ktlint]\nno-wildcard-imports = \"gate\"\n"),
        &[(".editorconfig", text)],
    );
    let out = repo.fz(&["setup", "sync"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(out.stderr.contains("do not pair up"), "{}", out.stderr);
    assert_eq!(
        std::fs::read_to_string(repo.path(".editorconfig")).unwrap(),
        text
    );
}

#[test]
fn a_biome_rule_without_its_group_is_a_config_error() {
    let repo = Repo::new("[lints.biome]\nnoDebugger = \"gate\"\n", &[]);
    let out = repo.fz(&[]);
    assert!(!out.ok);
    assert!(
        out.stderr
            .contains("[lints.biome] noDebugger: name the rule with its group"),
        "{}",
        out.stderr
    );
}

#[test]
fn a_managed_file_git_ignores_still_counts_for_the_check() {
    let config = "[settings.claude.permissions]\nallow = [\"Bash(fearlezz:*)\"]\n";
    let repo = Repo::new(config, &[(".gitignore", ".claude/\n")]);
    repo.fz(&["setup", "sync"]);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    assert!(repo.fz(&["run", "settings"]).ok);
    repo.write(".claude/settings.json", "{}\n");
    let out = repo.fz(&["run", "settings"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains(".claude/settings.json"),
        "{}",
        out.stdout
    );
}

#[test]
fn json_arrays_wrap_where_the_projects_formatter_wraps_them() {
    // As Biome 2.6.5 lays it out: a line of exactly 80 columns stays on one line.
    let fits = r#"["bbbb", "bbbb", "bbbb", "bbbb", "bbbb", "bbbb", "bbbb", "bbbbbbbbbbb"]"#;
    let config = format!("[settings.tsconfig.compilerOptions]\nb = {fits}\n");
    let repo = Repo::new(&config, &[]);
    assert!(repo.fz(&["setup", "sync"]).ok);
    let line = format!("    \"b\": {fits}");
    assert_eq!(line.len(), 80);
    let written = std::fs::read_to_string(repo.path("tsconfig.json")).unwrap();
    assert!(written.contains(&format!("{line}\n")), "{written}");

    // One more column wraps, unless the project's Biome allows wider lines.
    let longer = fits.replace("bbbbbbbbbbb", "bbbbbbbbbbbb");
    let config = format!("[settings.tsconfig.compilerOptions]\nb = {longer}\n");
    let repo = Repo::new(&config, &[]);
    assert!(repo.fz(&["setup", "sync"]).ok);
    let written = std::fs::read_to_string(repo.path("tsconfig.json")).unwrap();
    assert!(written.contains("    \"b\": [\n"), "{written}");
    let repo = Repo::new(
        &config,
        &[(
            "biome.json",
            "{\n  \"formatter\": { \"lineWidth\": 100 }\n}\n",
        )],
    );
    assert!(repo.fz(&["setup", "sync"]).ok);
    let written = std::fs::read_to_string(repo.path("tsconfig.json")).unwrap();
    assert!(
        written.contains(&format!("\t\t\"b\": {longer}\n")),
        "{written}"
    );
    // An idle Biome has no say where a check runs Prettier.
    let repo = Repo::new(
        &format!("use = [\"prettier\"]\n{config}"),
        &[
            ("biome.json", "{ \"formatter\": { \"lineWidth\": 100 } }\n"),
            (".prettierrc", "{}\n"),
        ],
    );
    assert!(repo.fz(&["setup", "sync"]).ok);
    let written = std::fs::read_to_string(repo.path("tsconfig.json")).unwrap();
    assert!(!written.contains(&longer), "{written}");
    // What Biome's own file says of JSON wins over what fearlezz.toml says of every language,
    // and a tab counts as wide as Biome counts it.
    let general =
        format!("use = [\"biome\"]\n{config}[settings.biome.formatter]\nlineWidth = 60\n");
    for (json, one_line) in [
        ("\"lineWidth\": 100", true),
        ("\"lineWidth\": 81", true),
        ("\"lineWidth\": 81, \"indentWidth\": 4", false),
    ] {
        let biome = format!("{{ \"json\": {{ \"formatter\": {{ {json} }} }} }}\n");
        let repo = Repo::new(&general, &[("biome.json", &biome)]);
        assert!(repo.fz(&["setup", "sync"]).ok);
        let written = std::fs::read_to_string(repo.path("tsconfig.json")).unwrap();
        assert_eq!(written.contains(&longer), one_line, "{json}: {written}");
    }
}

#[test]
fn the_biome_piece_keeps_biome_off_the_files_fearlezz_writes() {
    let repo = Repo::new("use = [\"biome\"]\n", &[]);
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    let biome = std::fs::read_to_string(repo.path("biome.json")).unwrap();
    for skipped in ["!.claude", "!.agents", "!.codex", "!.cursor"] {
        assert!(biome.contains(&format!("\"{skipped}\"")), "{biome}");
    }
    // Biome rejects the whole file over one rule it does not know; these started in nursery
    // and are not in Biome 2.6.6.
    assert!(!biome.contains("noComponentHookFactories"), "{biome}");
}

#[test]
fn the_biome_piece_has_biome_skip_what_git_ignores() {
    // `biome lint .` otherwise walks into ignored folders such as .devenv, whose profile links
    // lead into the nix store, and target folders full of generated code.
    let repo = Repo::new("use = [\"biome\"]\n", &[]);
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    let doc: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(repo.path("biome.json")).unwrap()).unwrap();
    assert_eq!(
        doc["vcs"],
        serde_json::json!({ "enabled": true, "clientKind": "git", "useIgnoreFile": true }),
        "{doc}"
    );
}

#[test]
fn framework_rules_run_only_with_their_framework_piece() {
    // Biome runs every rule it is given, so a Solid or Qwik rule in the biome piece would
    // gate a React project (`noReactSpecificProps` flags its className).
    let rules = |config: &str| {
        let repo = Repo::new(config, &[]);
        let out = repo.fz(&["setup", "sync"]);
        assert!(out.ok, "{}", out.stderr);
        std::fs::read_to_string(repo.path("biome.json")).unwrap()
    };
    let plain = rules("use = [\"biome\"]\n");
    for framework in [
        "useHookAtTopLevel",
        "noImgElement",
        "useQwikValidLexicalScope",
        "noReactSpecificProps",
        "useVueVForKey",
    ] {
        assert!(!plain.contains(framework), "{framework}: {plain}");
    }
    // Rules of JSX itself stay.
    assert!(plain.contains("\"noDuplicateJsxProps\""), "{plain}");

    let react = rules("use = [\"biome\", \"react\"]\n");
    assert!(
        react.contains("\"useHookAtTopLevel\": \"error\""),
        "{react}"
    );
    assert!(!react.contains("noReactSpecificProps"), "{react}");
    for (piece, rule) in [
        ("next", "noImgElement"),
        ("qwik", "useQwikValidLexicalScope"),
        ("solid", "noReactSpecificProps"),
        ("vue", "useVueVForKey"),
    ] {
        let with = rules(&format!("use = [\"biome\", \"{piece}\"]\n"));
        assert!(with.contains(&format!("\"{rule}\"")), "{piece}: {with}");
    }
}

#[test]
fn a_framework_package_json_depends_on_without_its_rules_is_a_finding() {
    // A project set up before the framework pieces existed has `use = ["biome"]` only, and
    // would lose its React rules without a word; the settings check names the piece to add.
    let package = r#"{"dependencies": {"react": "19.0.0", "vue": "3.5.0"}}"#;
    let finding = |config: &str| {
        let repo = Repo::new(config, &[("package.json", package)]);
        let sync = repo.fz(&["setup", "sync"]);
        assert!(sync.ok, "{}\n{}", sync.stdout, sync.stderr);
        repo.branch("feat/x");
        repo.fz(&["run", "--stage", "working", "--no-run"]);
        repo.fz(&["run", "settings"])
    };
    let out = finding("use = [\"biome\"]\n");
    assert!(!out.ok, "{}", out.stdout);
    for piece in ["react", "vue"] {
        assert!(
            out.stdout.contains(&format!(
                "package.json depends on {piece}, but no rule of the {piece} piece has a level"
            )),
            "{piece}: {}",
            out.stdout
        );
        assert!(
            out.stdout
                .contains(&format!("add \"{piece}\" to use in fearlezz.toml")),
            "{piece}: {}",
            out.stdout
        );
    }

    // oxlint runs a framework's rules only from its piece too.
    let out = finding("use = [\"oxlint\"]\n");
    assert!(
        out.stdout
            .contains("package.json depends on react, but no rule of the react piece has a level"),
        "{}",
        out.stdout
    );

    let out = finding("use = [\"biome\", \"react\", \"vue\"]\n");
    assert!(out.ok, "{}", out.stdout);
    // A project that does not lint with Biome through Fearlezz is told nothing.
    let out = finding("[settings.claude.permissions]\nallow = []\n");
    assert!(
        !out.stdout.contains("package.json depends on"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_project_whose_typescript_piece_still_lints_with_biome_is_led_to_the_biome_piece() {
    // Biome left the typescript piece. A project set up before has a biome.json Fearlezz wrote
    // and `use = ["typescript"]` only, so it would stop linting with Biome without a word.
    let repo = Repo::new(
        "use = [\"typescript\"]\n",
        &[(
            "biome.json",
            "{ \"linter\": { \"rules\": { \"preset\": \"none\" } } }\n",
        )],
    );
    assert!(repo.fz(&["setup", "sync"]).ok);
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    let out = repo.fz(&["run", "settings"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("biome.json is here, but no piece gives Biome its rules"),
        "{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("add \"biome\" to use in fearlezz.toml"),
        "{}",
        out.stdout
    );

    // `setup sync` says so too.
    let out = repo.fz(&["setup", "sync"]);
    assert!(
        out.stdout.contains(
            "hint: biome.json is here, but no piece gives Biome its rules and no check runs \
             Biome; add \"biome\" to use in fearlezz.toml"
        ),
        "{}",
        out.stdout
    );
    assert!(out.last_line().starts_with("next:"), "{}", out.stdout);

    // A biome.json the project wrote itself, without the typescript piece, is said too, as a
    // hint that holds nothing.
    let repo = Repo::new(
        "[check.tests]\nrun = \"true\"\nstage = \"working\"\n\n[settings.claude.permissions]\nallow = []\n",
        &[("biome.json", "{ \"formatter\": {} }\n")],
    );
    let out = repo.fz(&["setup", "sync"]);
    assert!(
        out.stdout
            .contains("hint: biome.json is here, but no piece gives Biome its rules"),
        "{}",
        out.stdout
    );
    repo.commit("settings");
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    let out = repo.fz(&["run", "settings"]);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("no piece gives Biome its rules"),
        "{}",
        out.stdout
    );

    // With the biome piece, without a biome.json, or with a check of the project's own that
    // runs Biome, nothing is said.
    for (config, files) in [
        (
            "use = [\"typescript\", \"biome\"]\n",
            &[("biome.json", "{}\n")][..],
        ),
        ("use = [\"typescript\"]\n", &[][..]),
        (
            "use = [\"typescript\"]\n[check.format]\nrun = \"bunx biome format .\"\nstage = \"working\"\n",
            &[("biome.json", "{ \"formatter\": {} }\n")][..],
        ),
    ] {
        let repo = Repo::new(config, files);
        let out = repo.fz(&["setup", "sync"]);
        assert!(out.ok, "{}", out.stderr);
        assert!(
            !out.stdout.contains("no piece gives Biome"),
            "{config}: {}",
            out.stdout
        );
        repo.branch("feat/x");
        repo.fz(&["run", "--stage", "working", "--no-run"]);
        let out = repo.fz(&["run", "settings"]);
        assert!(
            !out.stdout.contains("no piece gives Biome"),
            "{config}: {}",
            out.stdout
        );
    }
}

#[test]
fn the_flutter_piece_excludes_the_folders_flutter_adds_to_the_analyzer() {
    let repo = Repo::new("use = [\"flutter\"]\n", &[]);
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    let options = std::fs::read_to_string(repo.path("analysis_options.yaml")).unwrap();
    // `flutter test` appends whichever of these a missing platform folder asks for.
    for folder in [
        "build", "android", "ios", "web", "windows", "macos", "linux",
    ] {
        assert!(
            options.contains(&format!("    - \"{folder}/**\"\n")),
            "{options}"
        );
    }
}

#[test]
fn the_flutter_look_piece_writes_its_test_helpers_and_catches_their_drift() {
    let repo = Repo::new("use = [\"flutter-look\"]\n", &[]);
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    for file in [
        "look_test/fearlezz_look.dart",
        "look_test/flutter_test_config.dart",
    ] {
        assert!(
            out.stdout.contains(&format!("wrote {file}")),
            "{}",
            out.stdout
        );
    }
    let helper = std::fs::read_to_string(repo.path("look_test/fearlezz_look.dart")).unwrap();
    assert!(
        helper.starts_with("// Written by fearlezz setup sync"),
        "{helper}"
    );
    assert!(helper.contains("Future<void> still(WidgetTester tester, String id)"));
    // Current Dart lints flag `Future.value` of a synchronous value (`future_sync_value`), and
    // adopters cannot fix a file sync overwrites.
    let config = std::fs::read_to_string(repo.path("look_test/flutter_test_config.dart")).unwrap();
    assert!(config.contains("Future.syncValue("), "{config}");
    assert!(!config.contains("Future.value("), "{config}");
    repo.commit("synced");
    repo.branch("feat/x");
    repo.write("look_test/fearlezz_look.dart", "// mine now\n");
    let out = repo.fz(&["run", "settings"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains(
            "gate look_test/fearlezz_look.dart:1  settings  differs from the settings in \
             fearlezz.toml"
        ),
        "{}",
        out.stdout
    );
}

#[test]
fn the_flutter_look_helpers_sit_beside_the_look_tests_of_an_app_in_a_folder() {
    // The look tests in app/look_test import the helpers from their own folder.
    let repo = Repo::new(
        "use = [\"flutter-look\"]\n[check.flutter-look]\ndir = \"app\"\n",
        &[("app/pubspec.yaml", "name: app\n")],
    );
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    for file in [
        "app/look_test/fearlezz_look.dart",
        "app/look_test/flutter_test_config.dart",
    ] {
        assert!(
            out.stdout.contains(&format!("wrote {file}")),
            "{}",
            out.stdout
        );
    }
    assert!(!repo.path("look_test").exists());
    repo.commit("synced");
    repo.branch("feat/x");
    repo.write("app/look_test/fearlezz_look.dart", "// mine now\n");
    let out = repo.fz(&["run", "settings"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("gate app/look_test/fearlezz_look.dart:1  settings  differs"),
        "{}",
        out.stdout
    );
}

#[test]
fn the_flutter_look_helpers_follow_each_folder_and_stay_while_the_check_is_off() {
    // One look check per Flutter app: helpers beside each app's look tests.
    let apps = [
        ("a/pubspec.yaml", "name: a\n"),
        ("b/pubspec.yaml", "name: b\n"),
    ];
    let repo = Repo::new(
        "use = [\"flutter-look\"]\n[check.flutter-look]\neach = \"pubspec.yaml\"\n",
        &apps,
    );
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    for file in [
        "a/look_test/fearlezz_look.dart",
        "b/look_test/fearlezz_look.dart",
    ] {
        assert!(repo.path(file).exists(), "{file}: {}", out.stdout);
    }
    assert!(!repo.path("look_test").exists());

    // Turning the check off for a while leaves the helpers where its tests are.
    let repo = Repo::new(
        "use = [\"flutter-look\"]\n[check.flutter-look]\ndir = \"app\"\noff = true\n",
        &[("app/pubspec.yaml", "name: app\n")],
    );
    assert!(repo.fz(&["setup", "sync"]).ok);
    assert!(repo.path("app/look_test/fearlezz_look.dart").exists());
    assert!(!repo.path("look_test").exists());

    // So an off check's folder is read too: one outside the repository is refused.
    let repo = Repo::new(
        "use = [\"flutter-look\"]\n[check.flutter-look]\ndir = \"../app\"\noff = true\n",
        &[],
    );
    let out = repo.fz(&["setup", "sync"]);
    assert!(!out.ok, "{}", out.stdout);
    assert!(
        out.stderr.contains("check flutter-look: dir"),
        "{}",
        out.stderr
    );
}

/// Every development build says the same version, so the settings check's results are keyed on
/// what the binary ships: a result stored by a build of other files is never reused.
#[test]
fn settings_results_are_keyed_on_what_the_binary_ships() {
    let repo = workspace(PROJECT);
    repo.fz(&["setup", "sync"]);
    repo.commit("synced");
    assert!(repo.fz(&["run", "settings"]).ok);

    let results = repo.path(".git/fearlezz/results");
    let stored: Vec<serde_json::Value> = std::fs::read_dir(results)
        .unwrap()
        .flatten()
        .filter(|key| key.path().is_dir())
        .flat_map(|key| std::fs::read_dir(key.path()).unwrap().flatten())
        .filter(|f| f.path().extension().is_some_and(|x| x == "json"))
        .map(|f| serde_json::from_str(&std::fs::read_to_string(f.path()).unwrap()).unwrap())
        .filter(|r: &serde_json::Value| r["check"] == "settings")
        .collect();
    assert_eq!(stored.len(), 1, "{stored:?}");
    let crate_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(
        stored[0]["parts"]["(shipped)"],
        shipped::digest(crate_dir).unwrap().as_str(),
        "{:?}",
        stored[0]["parts"]
    );

    // The digest follows every source: a change to any one is another key, while a hidden
    // file is none.
    let other = tempfile::tempdir().unwrap();
    let sources = [
        "crates/fearlezz/Cargo.toml",
        "crates/fearlezz/CHANGELOG.md",
        "crates/fearlezz/src/main.rs",
        "crates/fearlezz/presets/rust.toml",
        "skills/fearlezz/SKILL.md",
        "skills/fearlezz/topics/checks.md",
        "Cargo.lock",
        "crates/fearlezz-proof/Cargo.toml",
        "crates/fearlezz-proof/src/lib.rs",
        "crates/fearlezz-compare/Cargo.toml",
        "crates/fearlezz-compare/src/lib.rs",
    ];
    for path in sources {
        let path = other.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "one\n").unwrap();
    }
    let dir = other.path().join("crates/fearlezz");
    let mut seen = vec![shipped::digest(&dir).unwrap()];
    std::fs::write(other.path().join("crates/fearlezz/src/.#main.rs"), "lock\n").unwrap();
    assert_eq!(
        seen[0],
        shipped::digest(&dir).unwrap(),
        "a hidden file ships nothing"
    );
    for path in sources {
        std::fs::write(other.path().join(path), "two\n").unwrap();
        let now = shipped::digest(&dir).unwrap();
        assert!(!seen.contains(&now), "{path} is not in the digest");
        seen.push(now);
    }
}

/// A synced project on `feat/x` with `config` and `files`, whose settings check runs after
/// the change writes `change`.
fn grown(config: &str, files: &[(&str, &str)], change: &[(&str, &str)]) -> common::Output {
    let repo = Repo::with_skill(config, files);
    let sync = repo.fz(&["setup", "sync"]);
    assert!(sync.ok, "{}\n{}", sync.stdout, sync.stderr);
    repo.commit("synced");
    repo.branch("feat/x");
    repo.fz(&["run", "--stage", "working", "--no-run"]);
    for (path, text) in change {
        repo.write(path, text);
    }
    repo.fz(&["run", "settings"])
}

const REACT: (&str, &str) = ("package.json", r#"{"dependencies": {"react": "19.0.0"}}"#);

#[test]
fn a_change_to_a_ui_no_check_takes_pictures_of_hints_at_them() {
    let out = grown("", &[REACT], &[("src/App.tsx", "export {};\n")]);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("hint src/App.tsx:1  pictures  this change could prove more: a web UI (react in package.json)")
            && out.stdout.contains("use = [\"playwright\"]"),
        "{}",
        out.stdout
    );

    // Only a change to the UI makes it timely.
    let out = grown("", &[REACT], &[("src/a.ts", "export {};\n")]);
    assert!(!out.stdout.contains("pictures"), "{}", out.stdout);

    // A check that takes stills is the proof it offers.
    let stills = "[check.look]\nrun = \"true\"\nstage = \"look\"\nstills = \"stills/**/*.png\"\n";
    let out = grown(stills, &[REACT], &[("src/App.tsx", "export {};\n")]);
    assert!(!out.stdout.contains("pictures"), "{}", out.stdout);

    // A repository turns it off through the lint levels.
    let off = "[lints.fearlezz]\npictures = \"off\"\n";
    let out = grown(off, &[REACT], &[("src/App.tsx", "export {};\n")]);
    assert!(!out.stdout.contains("pictures"), "{}", out.stdout);
}

#[test]
fn a_change_to_a_flutter_app_in_a_folder_hints_at_its_pictures_not_an_apple_apps() {
    let files = [
        (
            "app/pubspec.yaml",
            "name: app\ndependencies:\n  flutter:\n    sdk: flutter\n",
        ),
        (
            "app/macos/Runner.xcodeproj/project.pbxproj",
            "// !$*UTF8*$!\n",
        ),
    ];
    let out = grown("", &files, &[("app/lib/main.dart", "void main() {}\n")]);
    assert!(
        out.stdout.contains(
            "hint app/lib/main.dart:1  pictures  this change could prove more: a Flutter app (app/pubspec.yaml)"
        ),
        "{}",
        out.stdout
    );

    // Its generated Swift is Flutter's, so it hints at no Apple app.
    let out = grown(
        "",
        &files,
        &[("app/macos/Runner/AppDelegate.swift", "import Cocoa\n")],
    );
    assert!(!out.stdout.contains("an Apple app"), "{}", out.stdout);
}

#[test]
fn a_change_to_rendered_output_no_check_keeps_hints_at_texts() {
    let config = "[check.kustomize]\nrun = \"true\"\nstage = \"working\"\n";
    let out = grown(
        config,
        &[("deploy/kustomization.yaml", "resources: []\n")],
        &[("deploy/app.yaml", "kind: List\n")],
    );
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout
            .contains("texts  this change could prove more: kustomize renders output"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_readme_without_the_proofs_pictures_hints_at_them() {
    let config = "[check.look]\nrun = \"true\"\nstage = \"look\"\nstills = \"stills/**/*.png\"\n";
    let readme = ("README.md", "# app\n");
    let out = grown(
        config,
        &[readme],
        &[("README.md", "# app\n\nIt shows a list.\n")],
    );
    assert!(
        out.stdout
            .contains("hint README.md:1  readme-media  this change could prove more")
            && out.stdout.contains(
                "https://fearlezz.seamlezz.net/showcase/<owner>/<repo>/<check>/<picture>"
            )
            && out.stdout.contains("fearlezz setup showcase")
            && out.stdout.contains("Showcase media"),
        "{}",
        out.stdout
    );

    // A README that shows pictures from the proof host has them.
    let shown = "# app\n\n![home](https://fearlezz.seamlezz.net/showcase/acme/app/look/home.png)\n";
    let out = grown(
        config,
        &[("README.md", shown)],
        &[("README.md", &format!("{shown}More.\n"))],
    );
    assert!(!out.stdout.contains("readme-media"), "{}", out.stdout);
}

#[test]
fn a_hint_is_never_reused_on_a_branch_that_does_not_touch_its_files() {
    let repo = Repo::with_skill("", &[REACT, ("src/App.tsx", "export {};\n")]);
    let sync = repo.fz(&["setup", "sync"]);
    assert!(sync.ok, "{}\n{}", sync.stdout, sync.stderr);
    repo.commit("synced");
    repo.branch("feat/a");
    repo.write("src/App.tsx", "export const a = 1;\n");
    let out = repo.fz(&["run", "settings"]);
    assert!(
        out.stdout.contains("hint src/App.tsx:1  pictures"),
        "{}",
        out.stdout
    );

    // feat/a lands, and feat/b touches no UI: the same files, another change.
    repo.commit("a");
    repo.git(&["switch", "-q", "main"]);
    repo.git(&["merge", "-q", "--ff-only", "feat/a"]);
    repo.branch("feat/b");
    repo.write("src/a.ts", "export {};\n");
    let out = repo.fz(&["run", "settings"]);
    assert!(out.ok, "{}", out.stdout);
    assert!(!out.stdout.contains("pictures"), "{}", out.stdout);

    // And back on a change that touches it, the hint is due again.
    repo.write("src/App.tsx", "export const b = 1;\n");
    let out = repo.fz(&["run", "settings"]);
    assert!(
        out.stdout.contains("hint src/App.tsx:1  pictures"),
        "{}",
        out.stdout
    );
}

#[test]
fn a_hint_never_blocks_and_reads_well_anywhere() {
    // A level above hint is clamped: the hints only offer.
    let gate = "[lints.fearlezz]\npictures = \"gate\"\n";
    let out = grown(gate, &[REACT], &[("src/App.tsx", "export {};\n")]);
    assert!(out.ok, "{}", out.stdout);
    assert!(
        out.stdout.contains("hint src/App.tsx:1  pictures"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("say ask"), "{}", out.stdout);
}

#[test]
fn workflows_and_other_yaml_outside_the_rendered_folders_hint_nothing() {
    let config =
        "[check.kustomize]\nrun = \"true\"\nstage = \"working\"\neach = \"kustomization.yaml\"\n";
    for path in [
        ".github/workflows/ci.yml",
        ".github/dependabot.yml",
        "docs/notes.yaml",
    ] {
        let out = grown(
            config,
            &[("deploy/kustomization.yaml", "resources: []\n")],
            &[(path, "on: push\n")],
        );
        assert!(out.ok, "{path}: {}", out.stdout);
        assert!(!out.stdout.contains("texts"), "{path}: {}", out.stdout);
    }
}

#[test]
fn a_new_json_file_is_indented_as_the_projects_formatter_indents() {
    // Biome indents with a tab unless its settings say otherwise, so a file laid out with
    // spaces would fail the format check of the very project it was just written for.
    let indent = |config: &str, files: &[(&str, &str)], file: &str| {
        let repo = Repo::new(config, files);
        let out = repo.fz(&["setup", "sync"]);
        assert!(out.ok, "{}", out.stderr);
        let text = std::fs::read_to_string(repo.path(file)).unwrap();
        let line = text.lines().nth(1).unwrap().to_owned();
        let key = line.trim_start().to_owned();
        line.strip_suffix(&key).unwrap().to_owned()
    };
    let both = "use = [\"biome\", \"typescript\"]\n";
    let typescript = "use = [\"typescript\"]\n";
    let four =
        format!("{both}[settings.biome.formatter]\nindentStyle = \"space\"\nindentWidth = 4\n");
    let off = format!("{both}[settings.biome.formatter]\nenabled = false\n");
    let framework = "use = [\"oxlint\", \"prettier\", \"react\", \"typescript\"]\n";
    let lints_only = "use = [\"biome\", \"prettier\", \"typescript\"]\n\n\
                      [check.biome-format]\noff = true\n";
    let json_wins = "{ \"json\": { \"formatter\": { \"indentWidth\": 3 } } }";
    let own = "{ \"formatter\": { \"indentStyle\": \"space\", \"indentWidth\": 3 } }";
    for (config, files, file, expected) in [
        (both, &[][..], "biome.json", "\t"),
        (both, &[], "tsconfig.json", "\t"),
        // An existing file with nothing indented yet says nothing of its own.
        (both, &[("tsconfig.json", "{}\n")], "tsconfig.json", "\t"),
        (
            both,
            &[("tsconfig.json", "{\n  \"a\": 1\n}\n")],
            "tsconfig.json",
            "  ",
        ),
        (four.as_str(), &[], "tsconfig.json", "    "),
        (typescript, &[("biome.json", own)], "tsconfig.json", "   "),
        // Biome only lints here, so it has no say.
        (off.as_str(), &[], "tsconfig.json", "  "),
        (lints_only, &[], "tsconfig.json", "  "),
        (
            lints_only,
            &[("biome.json", "{}\n"), (".prettierrc", "{}\n")],
            "tsconfig.json",
            "  ",
        ),
        // Prettier formats here, whatever an idle biome.json says.
        (
            "use = [\"oxlint\", \"prettier\", \"typescript\"]\n",
            &[("biome.json", "{}\n")],
            "tsconfig.json",
            "  ",
        ),
        // Another file may say how Biome indents, so nothing is assumed.
        (
            both,
            &[("biome.json", "{ \"extends\": [\"./base.json\"] }")],
            "tsconfig.json",
            "  ",
        ),
        (
            both,
            &[(
                "biome.json",
                "{ \"formatter\": { \"useEditorconfig\": true } }",
            )],
            "tsconfig.json",
            "  ",
        ),
        // A framework piece has rules for Biome, which nothing here runs.
        (framework, &[(".prettierrc", "{}\n")], "tsconfig.json", "  "),
        (
            four.as_str(),
            &[("biome.json", json_wins)],
            "tsconfig.json",
            "   ",
        ),
        (
            typescript,
            &[(".prettierrc", "{ \"useTabs\": true }")],
            "tsconfig.json",
            "\t",
        ),
        (
            typescript,
            &[(".prettierrc", "{ \"tabWidth\": 4 }")],
            "tsconfig.json",
            "    ",
        ),
        (typescript, &[], "tsconfig.json", "  "),
    ] {
        assert_eq!(
            indent(config, files, file),
            expected,
            "{config}{files:?} {file}"
        );
    }
}

#[test]
fn setup_sync_names_the_tools_its_checks_miss() {
    let config = "[check.lint]\nrun = [\"absent-tool lint .\", \"true\"]\nstage = \"working\"\n\n\
                  [check.format]\nrun = \"absent-tool format .\"\nstage = \"working\"\n\n\
                  [check.own]\nrun = \"own-tool\"\nstage = \"working\"\n\n\
                  [check.installs]\nrun = [\"true\", \"absent-later\"]\nstage = \"working\"\n\n\
                  [check.glue]\nrun = \"MODE=x absent-too; $TOOL\"\nstage = \"working\"\n\n\
                  [check.tsc]\neach = \"package.json\"\nrun = \"folder-tool\"\nstage = \"working\"\n\n\
                  [settings.tsconfig]\ninclude = [\"src\"]\n";
    let repo = Repo::new(config, &[("web/package.json", "{}\n")]);
    executable(&repo.path("node_modules/.bin/own-tool"), "#!/bin/sh\n");
    executable(
        &repo.path("web/node_modules/.bin/folder-tool"),
        "#!/bin/sh\n",
    );
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    assert!(
        out.stdout.contains(
            "missing absent-tool: format, lint cannot run without it\n  fix: install absent-tool \
             where checks find it"
        ),
        "{}",
        out.stdout
    );
    assert_eq!(out.stdout.matches("missing ").count(), 1, "{}", out.stdout);
    assert_eq!(
        out.last_line(),
        "next: install what is missing, then commit the written files with the change"
    );
}

#[test]
fn setup_sync_does_not_wait_for_what_the_shell_leaves_running() {
    let repo = Repo::new(
        "[env]\nshell = \"./shell\"\n\n[check.a]\nrun = \"absent-tool\"\nstage = \"working\"\n\n\
         [settings.tsconfig]\ninclude = [\"src\"]\n",
        &[],
    );
    executable(
        &repo.path("shell"),
        "#!/bin/sh\nprintf unfinished\nsleep 30 &\nexec \"$@\"\n",
    );
    let started = std::time::Instant::now();
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    assert!(
        out.stdout.contains("missing absent-tool: a "),
        "{}",
        out.stdout
    );
    let took = started.elapsed();
    assert!(took < std::time::Duration::from_secs(20), "{took:?}");
}

#[test]
fn setup_sync_leaves_the_tools_a_preparation_brings_alone() {
    let repo = Repo::new(
        "[env]\nprepare = \"npm ci\"\n\n[check.a]\nrun = \"absent-tool\"\nstage = \"working\"\n\n\
         [settings.tsconfig]\ninclude = [\"src\"]\n",
        &[],
    );
    let out = repo.fz(&["setup", "sync"]);
    assert!(out.ok, "{}", out.stderr);
    assert!(!out.stdout.contains("missing"), "{}", out.stdout);
    assert_eq!(
        out.last_line(),
        "next: commit the written files with the change"
    );
}
