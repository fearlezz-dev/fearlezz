//! Comments and attributes that silence a linter: a proof that passes says which new ones
//! silence a rule that blocks, or every rule, lists the others, and never blocks on any.

// Clippy applies its test allowances (unwrap, expect, panic) only to cfg(test) code.
#![cfg(test)]

mod common;

use common::Repo;
use serde_json::{Value, json};

/// A linter for every language that finds nothing, with a rule of each kind.
const CONFIG: &str = r#"
[check.lint]
run = 'true > "$FEARLEZZ_OUT/findings.jsonl"'
stage = "working"
findings = { read = "jsonl", lints = ["clippy", "rustc", "biome", "eslint", "oxlint", "ruff", "detekt", "golangci", "dart"] }

[settings.clippy]
allow-expect-in-tests = true

[lints.clippy]
unwrap_used = "gate"
expect_used = "gate"
too_many_lines = "hint"

[lints.rustc]
dead_code = "flag"

[lints.biome]
"suspicious/noExplicitAny" = "gate"
"style/useConst" = "hint"

[lints.eslint]
no-debugger = "gate"
no-console = "hint"

[lints.oxlint]
"typescript/no-floating-promises" = "gate"

[lints.ruff]
F401 = "gate"
E501 = "hint"

[lints.detekt]
"style/MagicNumber" = "gate"

[lints.golangci]
errcheck = "gate"
lll = "hint"

[lints.dart]
avoid_print = "gate"
prefer_const = "hint"
"#;

const SAYS: &str = "silences a lint rule that blocks, or every rule";

/// What the proof of a change from the files `before` to the files `after` (None takes one
/// away) says of its suppressions, as `rule@file:line` with `*` for every rule: those it warns
/// of, and the others.
fn change(before: &[(&str, &str)], after: &[(&str, Option<&str>)]) -> (Vec<String>, Vec<String>) {
    let (out, proof) = prove(CONFIG, before, after);
    let mut warned = Vec::new();
    let mut listed = Vec::new();
    for s in proof["suppressions"].as_array().into_iter().flatten() {
        let said = format!(
            "{}@{}:{}",
            s["rule"].as_str().unwrap_or("*"),
            s["file"].as_str().unwrap(),
            s["line"]
        );
        if s["silences"] == "other" {
            listed.push(said);
        } else {
            warned.push(said);
        }
    }
    assert_eq!(
        out.stdout.contains(SAYS),
        !warned.is_empty(),
        "{}",
        out.stdout
    );
    (warned, listed)
}

/// A repository of `files` whose tools have their rules, on a branch of its own.
fn synced(config: &str, files: &[(&str, &str)]) -> Repo {
    let repo = Repo::new(config, files);
    repo.write(".gitignore", "out/\n");
    repo.write(
        "Cargo.toml",
        "[package]\nname = \"a\"\nversion = \"0.1.0\"\n",
    );
    let sync = repo.fz(&["setup", "sync"]);
    assert!(sync.ok, "{}\n{}", sync.stdout, sync.stderr);
    repo.commit("chore: sync");
    repo.branch("change");
    repo
}

fn prove(
    config: &str,
    before: &[(&str, &str)],
    after: &[(&str, Option<&str>)],
) -> (common::Output, Value) {
    let repo = synced(config, before);
    for (path, text) in after {
        match text {
            Some(text) => repo.write(path, text),
            None => std::fs::remove_file(repo.path(path)).unwrap(),
        }
    }
    repo.commit("refactor: a");
    let bundle = repo.path("out");
    let out = repo.fz(&["run", "--ci", "--proof", bundle.to_str().unwrap()]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let proof = serde_json::from_slice(&std::fs::read(bundle.join("proof.json")).unwrap()).unwrap();
    (out, proof)
}

/// The suppressions of new files alone.
fn new(files: &[(&str, &str)]) -> (Vec<String>, Vec<String>) {
    let files: Vec<_> = files.iter().map(|(p, t)| (*p, Some(*t))).collect();
    change(&[("README", "a\n")], &files)
}

fn none() -> (Vec<String>, Vec<String>) {
    (Vec::new(), Vec::new())
}

#[test]
fn a_new_suppression_of_a_rule_that_blocks_is_told_whatever_its_reason() {
    let (out, proof) = prove(
        CONFIG,
        &[("src/lib.rs", "pub fn a() {}\n")],
        &[(
            "src/lib.rs",
            Some(
                "#[expect(\n    clippy::unwrap_used,\n    reason = \"it (never) fails\"\n)]\n\
                 pub fn a() {}\n\n#[allow(dead_code)]\nfn b() {}\n",
            ),
        )],
    );
    for line in [
        "What this proof does not show:",
        "  the change silences a lint rule that blocks, or every rule, in 1 place: \
         `clippy::unwrap_used` at src/lib.rs:2",
        "new lint suppression, no rule that blocks: `dead_code` at src/lib.rs:7",
    ] {
        assert!(out.stdout.contains(line), "{line}\n{}", out.stdout);
    }
    assert_eq!(
        proof["suppressions"],
        json!([
            {"file": "src/lib.rs", "line": 2, "rule": "clippy::unwrap_used", "silences": "blocking"},
            {"file": "src/lib.rs", "line": 7, "rule": "dead_code", "silences": "other"},
        ])
    );
}

#[test]
fn the_final_stage_tells_it_too_and_is_ready() {
    let repo = synced(CONFIG, &[("a.go", "package a\n")]);
    repo.write("a.go", "package a\n\nvar b = c() //nolint\n");
    repo.commit("refactor: a");
    let out = repo.fz(&["run", "--stage", "merge", "--reason", "done"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout.contains("in 1 place: every rule at a.go:3"),
        "{}",
        out.stdout
    );
    assert_eq!(out.last_line(), "next: all proof is in: ready to merge");
}

#[test]
fn each_tool_says_it_in_its_own_words() {
    let (warned, listed) = new(&[
        (
            "a.rs",
            "#![allow(warnings)]\n#[cfg_attr(unix, allow(clippy::too_many_lines, clippy::unwrap_used))]\nfn a() {}\n#[allow(clippy::pedantic)]\nfn b() {}\n",
        ),
        (
            "b.ts",
            "// biome-ignore lint/suspicious/noExplicitAny: it is any\nlet a: any;\n// biome-ignore lint: all\nlet b;\n// biome-ignore lint/style/useConst: later\nlet c;\n// biome-ignore format: a table\nlet d;\n",
        ),
        (
            "c.ts",
            "debugger; // eslint-disable-line no-debugger, no-console -- why, not\n/* eslint-disable */\n// eslint-disable-next-line @typescript-eslint/no-floating-promises\nf();\n// @ts-expect-error it is wrong\ng(1);\n",
        ),
        (
            "d.py",
            "import a  # noqa: F401\nb = 1  # noqa\nc = 1  # noqa: E501\nd = 1  # type: ignore[arg-type]\ne = 1  # type: ignore\n",
        ),
        (
            "e.kt",
            "@Suppress(\"MagicNumber\", \"UNCHECKED_CAST\")\nval a = 7\n@file:Suppress(\"all\")\n",
        ),
        (
            "f.go",
            "package f\n\nvar a = b() //nolint:errcheck,lll // no error\n",
        ),
        (
            "g.dart",
            "// ignore: avoid_print, prefer_const\nvoid a() {}\n// ignore_for_file: type=lint\n",
        ),
        ("h.sh", "# shellcheck disable=SC2086\necho $a\n"),
        (
            "i.svelte",
            "<script>\n  let a;\n</script>\n<!-- svelte-ignore a11y_autofocus -->\n<input />\n",
        ),
        (
            "j.yaml",
            "key: abc # gitleaks:allow\nuses: a # zizmor: ignore[unpinned-uses]\n",
        ),
    ]);
    assert_eq!(
        warned,
        [
            "warnings@a.rs:1",
            "clippy::unwrap_used@a.rs:2",
            "clippy::pedantic@a.rs:4",
            "lint/suspicious/noExplicitAny@b.ts:1",
            "*@b.ts:3",
            "no-debugger@c.ts:1",
            "*@c.ts:2",
            "@typescript-eslint/no-floating-promises@c.ts:3",
            "*@c.ts:5",
            "F401@d.py:1",
            "*@d.py:2",
            "*@d.py:5",
            "MagicNumber@e.kt:1",
            "*@e.kt:3",
            "errcheck@f.go:3",
            "avoid_print@g.dart:1",
            "*@g.dart:3",
            "*@j.yaml:1",
        ]
    );
    assert_eq!(
        listed,
        [
            "clippy::too_many_lines@a.rs:2",
            "lint/style/useConst@b.ts:5",
            "no-console@c.ts:1",
            "E501@d.py:3",
            "arg-type@d.py:4",
            "UNCHECKED_CAST@e.kt:1",
            "lll@f.go:3",
            "prefer_const@g.dart:1",
            "SC2086@h.sh:1",
            "a11y_autofocus@i.svelte:4",
            "unpinned-uses@j.yaml:2",
        ]
    );
}

#[test]
fn words_in_a_string_or_in_prose_silence_nothing() {
    let found = new(&[
        (
            "a.rs",
            "const A: &str = r#\"\n#[allow(clippy::unwrap_used)]\n\"quoted\" // nolint\n\"#;\n/// Never write `#[allow(clippy::unwrap_used)]`.\n// #[allow(warnings)]\nconst B: char = '\"';\nfn c<'a>(d: &'a str) {}\nconst E: &str = \"\n#[allow(warnings)]\";\n",
        ),
        (
            "b.ts",
            "const a = \"// eslint-disable-line\";\nconst b = `\n// @ts-ignore\n${c(`// @ts-ignore`)}\n/* eslint-disable */`;\n// We took the eslint-disable away.\nconst d = /[`\"/*]/;\nconst e = `// @ts-nocheck`;\n",
        ),
        (
            "c.py",
            "\"\"\"\n# noqa\n\"\"\"\na = '# type: ignore'\n# There is no noqa here.\n",
        ),
        ("d.sh", "echo '\n# shellcheck disable=SC2086\n' \"${#a}\"\n"),
        (
            "f.ts",
            "// a(); // eslint-disable-line no-debugger\n// Write // @ts-ignore above it.\n",
        ),
        (
            "g.go",
            "package g\n\n// Never write //nolint:errcheck here.\n",
        ),
        ("h.py", "# Use `# noqa: F401` for it.\n"),
        ("i.html", "<p>// @ts-ignore</p>\n"),
        ("docs.md", "<!-- eslint-disable -->\n# noqa\n"),
        ("tests/fixtures/e.ts", "// @ts-ignore\na();\n"),
        ("vendor/f.go", "package f //nolint\n"),
    ]);
    assert_eq!(found, none());
}

/// Whether changing one file from `before` to `after` silences anything new.
fn edit(path: &str, before: &str, after: &str) -> bool {
    let (warned, listed) = change(&[(path, before)], &[(path, Some(after))]);
    !warned.is_empty() || !listed.is_empty()
}

#[test]
fn one_that_was_there_already_is_not_new() {
    let old = "#[allow(clippy::unwrap_used)]\nfn a() {\n    b();\n}\n\nfn c() {}\n";
    // In its place, over a function with another name, with a reason it did not have.
    let renamed = old
        .replace("fn a", "fn a2")
        .replace("used)", "used, reason = \"r\")");
    assert!(!edit("a.rs", old, &renamed));
    // Moved within its file.
    let moved =
        "fn c() {}\n\n#[allow(clippy::unwrap_used, reason = \"r\")]\nfn a() {\n    b();\n}\n";
    assert!(!edit("a.rs", old, moved));
    // Moved into another file, whose own indent it takes.
    let found = change(
        &[("a.rs", old), ("b.rs", "fn d() {}\n")],
        &[
            ("a.rs", Some("fn c() {}\n")),
            (
                "b.rs",
                Some(
                    "fn d() {}\nmod e {\n    #[allow(clippy::unwrap_used)]\n    fn a() {\n        b();\n    }\n}\n",
                ),
            ),
        ],
    );
    assert_eq!(found, none());
    // Its file renamed, and changed right where it is.
    let script = |from: &str| {
        format!(
            "/* eslint-disable no-debugger */\nimport a from '{from}';\na();\nb();\nc();\nd();\n"
        )
    };
    let found = change(
        &[("a.ts", &script("./a"))],
        &[("a.ts", None), ("x/a.ts", Some(&script("../a")))],
    );
    assert_eq!(found, none());
    // Its file renamed, and its code taken to another file at once.
    let rest = "fn d() {\n    1;\n    2;\n    3;\n    4;\n    5;\n    6;\n    7;\n}\n";
    let found = change(
        &[("a.rs", &format!("{rest}{old}"))],
        &[
            ("a.rs", None),
            ("a/mod.rs", Some(rest)),
            ("a/x.rs", Some(old)),
        ],
    );
    assert_eq!(found, none());
    // A module of tests that gets a file of its own, where nothing says `cfg(test)`.
    let tests = |inner: &str| format!("{inner}#[allow(clippy::unwrap_used)]\nfn t() {{}}\n");
    let inner = "#![allow(clippy::expect_used)]\n\n";
    let found = change(
        &[(
            "a.rs",
            &format!(
                "fn a() {{}}\n\n#[cfg(test)]\nmod tests {{\n    {}}}\n",
                tests(inner)
            ),
        )],
        &[
            ("a.rs", Some("fn a() {}\n\n#[cfg(test)]\nmod tests;\n")),
            ("a/tests.rs", Some(&tests(inner))),
        ],
    );
    assert_eq!(found, none());
    // One by another name, and test code that joins the tests beside the source.
    let module =
        "#[cfg(test)]\nmod checks {\n    #[allow(clippy::unwrap_used)]\n    fn t() {}\n}\n";
    for (rest, path) in [
        (
            "#[cfg(test)]\n#[rustfmt::skip]\nmod checks;\n",
            "a/checks.rs",
        ),
        (
            "#[path = \"a_checks.rs\"]\n#[cfg(test)]\nmod checks;\n",
            "a_checks.rs",
        ),
        ("fn a() {}\n", "tests/b.rs"),
        // A module of tests that was there already, declared where nothing changed.
        ("fn a() {}\n", "known.rs"),
    ] {
        let found = change(
            &[
                ("a.rs", module),
                ("lib.rs", "mod a;\n#[cfg(test)]\nmod known;\n"),
                ("known.rs", "fn k() {}\n"),
            ],
            &[("a.rs", Some(rest)), (path, Some(&tests("")))],
        );
        assert_eq!(found, none(), "{path}");
    }
    // Another rule's block in the file going away.
    let head = "/* eslint-disable no-debugger */\na();\n";
    let block = "/* eslint-disable no-console */\nb();\n/* eslint-enable no-console */\n";
    assert!(!edit("a.ts", &format!("{head}{block}"), head));
    assert!(!edit(
        "a.ts",
        &format!("{head}{block}"),
        &format!("{head}{block}c(); // eslint-disable-line no-debugger\n")
    ));
    // The end of a block in a page, on a line with more or alone.
    let page = |end: &str| format!("{{#if a}}<b>x</b>{end}</p>\n<!-- eslint-disable -->\n");
    assert!(!edit("a.svelte", &page("{/if}"), &page("{/if}\n")));
}

#[test]
fn a_narrower_one_is_not_new_and_a_wider_one_is() {
    for (path, wide, narrow) in [
        (
            "a.ts",
            "// eslint-disable-next-line\na();\n",
            "// eslint-disable-next-line no-debugger\na();\n",
        ),
        (
            "a.ts",
            "/* eslint-disable */\na();\n\nb();\n",
            "a();\n\nb(); // eslint-disable-line no-debugger\n",
        ),
        ("a.py", "a = 1  # noqa\n", "a = 1  # noqa: F401, E501\n"),
        (
            "a.ts",
            "// biome-ignore lint/suspicious: r\nlet a;\n",
            "// biome-ignore lint/suspicious/noExplicitAny: r\nlet a;\n",
        ),
        (
            "a.rs",
            "#![allow(warnings)]\nfn a() {}\n",
            "#![allow(dead_code)]\nfn a() {}\n",
        ),
        (
            "a.rs",
            "#[allow(unused)]\nfn a() {}\n",
            "#[allow(dead_code, unused_variables)]\nfn a() {}\n",
        ),
        (
            "a.rs",
            "#[allow(clippy::pedantic)]\nfn a() {}\n",
            "#[allow(clippy::too_many_lines)]\nfn a() {}\n",
        ),
        (
            "a.rs",
            "#![allow(clippy::unwrap_used)]\n\nfn a() {}\n",
            "#[allow(clippy::unwrap_used)]\nfn a() {}\n",
        ),
        (
            "a.rs",
            "#![allow(clippy::unwrap_used)]\nfn a() {}\n",
            "#![cfg_attr(test, allow(clippy::unwrap_used))]\nfn a() {}\n",
        ),
        (
            "a.rs",
            "#[allow(warnings)]\nfn a() {}\n",
            "#[allow(\n    clippy::too_many_lines,\n    clippy::unwrap_used\n)]\nfn a() {}\n",
        ),
    ] {
        assert!(!edit(path, wide, narrow), "{narrow}");
        assert!(edit(path, narrow, wide), "{wide}");
    }
    // A group makes no room for a rule of another tool.
    let lint = |name: &str| format!("#[allow({name})]\nfn a() {{}}\n");
    assert!(edit("a.rs", &lint("unused"), &lint("clippy::unwrap_used")));
    assert!(edit("a.rs", &lint("clippy::all"), &lint("dead_code")));
    // Nor one of clippy's that is still there for another of its rules, or for a wider group.
    let file = "#![allow(clippy::pedantic)]\n\nfn b() {}\n";
    for name in ["clippy::unwrap_used", "clippy::restriction"] {
        assert!(edit("a.rs", file, &format!("{file}\n{}", lint(name))));
    }
    assert!(edit("a.rs", &lint("clippy::style"), &lint("clippy::all")));
    // One wide one makes room for one line, not for more.
    assert!(edit(
        "a.py",
        "import a  # noqa\n",
        "import a  # noqa: F401\nimport b  # noqa: F401\n"
    ));
    // Another condition is another place.
    let on =
        |when: &str| format!("#![cfg_attr({when}, allow(clippy::unwrap_used))]\nfn a() {{}}\n");
    assert!(!edit(
        "a.rs",
        &on("windows"),
        &format!("{}fn b() {{}}\n", on("windows"))
    ));
    assert!(edit("a.rs", &on("windows"), &on("any(windows, unix)")));
    assert!(edit(
        "a.rs",
        &on("any(test, unix)"),
        "#![allow(clippy::unwrap_used)]\nfn a() {}\n"
    ));
    // ESLint's comment for a file holds from its own line on.
    let low = "a();\n\nb();\n/* eslint-disable no-debugger */\nc();\n";
    assert!(edit(
        "a.ts",
        low,
        &low.replace("a();", "a(); // eslint-disable-line no-debugger")
    ));
    assert!(!edit(
        "a.ts",
        low,
        &low.replace("c();", "c(); // eslint-disable-line no-debugger")
    ));
    // What holds for a part of a file says nothing of the rest.
    let part = "/* eslint-disable no-debugger */\na();\n/* eslint-enable */\nb();\n";
    assert!(edit(
        "a.ts",
        part,
        &format!("{part}\nc(); // eslint-disable-line no-debugger\n")
    ));
}

#[test]
fn a_copy_and_one_taken_from_elsewhere_are_new() {
    let old = "#[allow(clippy::unwrap_used)]\nfn a() {}\n";
    // The old one is still there, so the same words elsewhere are one more.
    let (warned, _) = change(
        &[("a.rs", old)],
        &[
            ("a.rs", Some(&format!("{old}fn b() {{}}\n"))),
            ("b.rs", Some(old)),
        ],
    );
    assert_eq!(warned, ["clippy::unwrap_used@b.rs:1"]);
    // One that went from other code buys none here.
    let (warned, _) = change(
        &[("a.rs", old), ("b.rs", "fn c() {}\n")],
        &[
            ("a.rs", Some("fn a() {}\n")),
            ("b.rs", Some("#[allow(clippy::unwrap_used)]\nfn c() {}\n")),
        ],
    );
    assert_eq!(warned, ["clippy::unwrap_used@b.rs:1"]);
    // Nor in the same file.
    let filler = "fn b() {}\n\nfn b2() {}\n\n";
    assert!(edit(
        "a.rs",
        &format!("{old}{filler}"),
        &format!("{filler}#[allow(clippy::unwrap_used)]\nfn c() {{}}\n")
    ));
    // A file moved whole pays for no copy of its code.
    let (warned, _) = change(
        &[("a.rs", old)],
        &[
            ("a.rs", None),
            ("b.rs", Some(old)),
            ("c.rs", Some(&format!("fn d() {{}}\n{old}"))),
        ],
    );
    assert_eq!(warned, ["clippy::unwrap_used@c.rs:2"]);
    // One that held for tests alone is new where it holds for more, here or in another file.
    let tests = "#[cfg(test)]\nmod tests {\n    #[allow(clippy::unwrap_used)]\n    fn t() {}\n}\n";
    assert!(edit("a.rs", tests, &tests.replace("#[cfg(test)]\n", "")));
    for rest in ["fn a() {}\n", "#[cfg(test)]\nfn a() {}\n\nmod b;\n"] {
        let (warned, _) = change(
            &[("a.rs", tests)],
            &[
                ("a.rs", Some(rest)),
                ("b.rs", Some("#[allow(clippy::unwrap_used)]\nfn t() {}\n")),
            ],
        );
        assert_eq!(warned, ["clippy::unwrap_used@b.rs:1"], "{rest}");
    }
    // Nor is every `mod.rs` test code because one that a `path` names is.
    let (warned, _) = change(
        &[
            ("a.rs", tests),
            ("c.rs", "#[cfg(test)]\n#[path = \"d/mod.rs\"]\nmod d;\n"),
        ],
        &[
            ("a.rs", Some("fn a() {}\n")),
            (
                "c.rs",
                Some("#[cfg(test)]\n#[path = \"d/mod.rs\"]\nmod e;\n"),
            ),
            (
                "b/mod.rs",
                Some("#[allow(clippy::unwrap_used)]\nfn t() {}\n"),
            ),
        ],
    );
    assert_eq!(warned, ["clippy::unwrap_used@b/mod.rs:1"]);
    // A second one in a file names the new one, not the first.
    let (warned, _) = change(
        &[("a.rs", old)],
        &[(
            "a.rs",
            Some(
                "#[allow(clippy::unwrap_used)]\nfn z() {}\n#[allow(clippy::unwrap_used)]\nfn a() {}\n",
            ),
        )],
    );
    assert_eq!(warned, ["clippy::unwrap_used@a.rs:1"]);
}

#[test]
fn of_two_on_code_that_reads_the_same_the_new_one_is_told() {
    // The new one is above the old one, on a line that says nothing of which is which.
    let go = |name: &str| format!("func {name}() {{\n\tdefer f.Close() //nolint:errcheck\n}}\n");
    let rust = |name: &str| {
        format!(
            "#[allow(clippy::unwrap_used)]\n#[derive(Debug)]\nstruct {name} {{\n    a: u8,\n}}\n"
        )
    };
    let page = |name: &str| {
        format!(
            "const {name} = () => (\n  <p>\n    {{/* eslint-disable-next-line no-debugger */}}\n    <{name} />\n  </p>\n);\n"
        )
    };
    for (path, old, new, told) in [
        ("a.go", go("b"), go("a"), "errcheck@a.go:2"),
        ("a.rs", rust("B"), rust("A"), "clippy::unwrap_used@a.rs:1"),
        ("a.tsx", page("B"), page("A"), "no-debugger@a.tsx:3"),
    ] {
        let (warned, _) = change(&[(path, &old)], &[(path, Some(&format!("{new}\n{old}")))]);
        assert_eq!(warned, [told]);
    }
    // One taken from other code buys none, in the same file or another.
    let without = |text: &str, line: &str| text.replace(line, "");
    for (ext, old, new, line, told) in [
        (
            "tsx",
            page("B"),
            page("A"),
            "    {/* eslint-disable-next-line no-debugger */}\n",
            "no-debugger@b.tsx:3",
        ),
        (
            "rs",
            rust("B"),
            rust("A"),
            "#[allow(clippy::unwrap_used)]\n",
            "clippy::unwrap_used@b.rs:1",
        ),
    ] {
        let (a, b) = (format!("a.{ext}"), format!("b.{ext}"));
        let (warned, _) = change(
            &[(&a, &old), (&b, &without(&new, line))],
            &[(&a, Some(&without(&old, line))), (&b, Some(&new))],
        );
        assert_eq!(warned, [told]);
    }
}

#[test]
fn a_rule_tests_may_break_does_not_block_there() {
    let helper = "#[allow(clippy::expect_used, clippy::unwrap_used)]\nfn a() {}\n";
    let inside = "#![cfg_attr(test, allow(clippy::expect_used))]\nfn b() {}\n\n#[cfg(test)]\nmod tests {\n    #[allow(clippy::expect_used)]\n    fn c() {}\n}\n\n#[allow(clippy::expect_used)]\n#[tokio::test]\nasync fn d(a: [u8; 4]) {}\n";
    let (warned, listed) = new(&[
        ("tests/a.rs", helper),
        ("src/a.rs", helper),
        ("src/b.rs", inside),
        // Over several lines, with a comment between it and what makes it a test.
        (
            "src/d.rs",
            "fn a() {}\n\n#[expect(\n    clippy::expect_used,\n    reason = \"[r\"\n)]\n/// Why.\n#[test]\nfn b() {}\n",
        ),
        // A call of a function named `test` makes no test of what follows it.
        (
            "src/c.rs",
            "fn a() {\n    crate::test(1);\n}\n\n#[allow(clippy::expect_used)]\nfn b() {}\n",
        ),
        (
            "src/e.rs",
            "#[allow(clippy::expect_used)] fn a() { crate::test(1) }\nfn b() {}\n",
        ),
    ]);
    assert_eq!(
        warned,
        [
            "clippy::expect_used@src/a.rs:1",
            "clippy::unwrap_used@src/a.rs:1",
            "clippy::expect_used@src/c.rs:5",
            "clippy::expect_used@src/e.rs:1",
            "clippy::unwrap_used@tests/a.rs:1"
        ]
    );
    assert_eq!(
        listed,
        [
            "clippy::expect_used@src/b.rs:1",
            "clippy::expect_used@src/b.rs:6",
            "clippy::expect_used@src/b.rs:10",
            "clippy::expect_used@src/d.rs:4",
            "clippy::expect_used@tests/a.rs:1"
        ]
    );
    // A module of tests in a file of its own, declared where nothing changed or beside it, and
    // a file by that name that is none.
    let inner = "#![allow(clippy::expect_used)]\nfn t() {}\n";
    let (warned, listed) = change(
        &[
            ("src/lib.rs", "mod a;\n#[cfg(test)]\nmod checks;\n"),
            ("src/a.rs", "#[cfg(test)]\nmod checks;\n"),
        ],
        &[
            ("src/checks/mod.rs", Some(inner)),
            ("src/a/checks.rs", Some(inner)),
            ("src/b/checks.rs", Some(inner)),
            // `mod checks;` in d.rs is d/checks.rs, not the file beside it.
            ("src/b/d.rs", Some("#[cfg(test)]\nmod checks;\n")),
            (
                "src/c.rs",
                Some("#[cfg(test)]\n#[path = \"./c_tests.rs\"]\nmod t;\n"),
            ),
            ("src/c_tests.rs", Some(inner)),
        ],
    );
    assert_eq!(warned, ["clippy::expect_used@src/b/checks.rs:1"]);
    assert_eq!(
        listed,
        [
            "clippy::expect_used@src/a/checks.rs:1",
            "clippy::expect_used@src/c_tests.rs:1",
            "clippy::expect_used@src/checks/mod.rs:1"
        ]
    );
}

#[test]
fn generated_files_and_files_that_need_no_proof_are_left_out() {
    let config = format!(
        "no_proof = [\"notes/**\"]\n{CONFIG}\n[check.gen]\nrun = \"true\"\nstage = \"working\"\ngenerates = [\"gen/**\"]\n"
    );
    let ignore = Some("// @ts-nocheck\n");
    let (_, proof) = prove(
        &config,
        &[("README", "a\n")],
        &[
            ("gen/a.ts", ignore),
            ("notes/b.ts", ignore),
            ("c.ts", ignore),
        ],
    );
    let files: Vec<_> = proof["suppressions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["file"].as_str().unwrap())
        .collect();
    assert_eq!(files, ["c.ts"]);
}

#[test]
fn a_split_run_says_it_once_in_the_gate_and_its_summary() {
    let platform = format!(
        "[platform.here]\nos = \"{}\"\nruns-on = \"here\"\ndefault = true\n{CONFIG}",
        std::env::consts::OS
    );
    let repo = synced(&platform, &[("a.ts", "a();\n")]);
    repo.write(".gitignore", "out/\nlegs/\n");
    repo.write(
        "a.ts",
        "// @ts-ignore\na();\nb(); // eslint-disable-line no-console\n",
    );
    repo.commit("refactor: a");
    let leg = repo.path("legs/here");
    let out = repo.fz(&[
        "run",
        "--ci",
        "--leg",
        "here",
        "--proof",
        leg.to_str().unwrap(),
    ]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(!out.stdout.contains("silence"), "{}", out.stdout);
    let (legs, bundle, summary) = (repo.path("legs"), repo.path("out"), repo.path("out.md"));
    let out = repo.fz_env(
        &[
            "run",
            "--ci",
            "--gate",
            legs.to_str().unwrap(),
            "--proof",
            bundle.to_str().unwrap(),
        ],
        &[("GITHUB_STEP_SUMMARY", summary.to_str().unwrap())],
    );
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    let summary = std::fs::read_to_string(summary).unwrap();
    for said in [&out.stdout, &summary] {
        assert_eq!(said.matches(SAYS).count(), 1, "{said}");
        assert!(said.contains("every rule at a.ts:1"), "{said}");
        assert!(said.contains("`no-console` at a.ts:3"), "{said}");
    }
}

#[test]
fn every_way_a_linter_takes_it_counts() {
    for (path, line, rule) in [
        (
            "a.go",
            "var a = b() //nolint:lll, errcheck // why",
            "errcheck",
        ),
        ("a.ts", "/* eslint no-debugger: \"off\" */", "no-debugger"),
        ("a.ts", "/* Why.\n * @ts-ignore */\na();", "*"),
        ("resources/js/a.ts", "// @ts-nocheck", "*"),
        ("a.py", "import a# NoQA: F401", "F401"),
        ("a.py", "# ruff: disable[F401]", "F401"),
        ("a.py", "a = 1  # why # noqa", "*"),
        ("a.kt", "@Suppress(\"detekt:all\")", "*"),
        (
            "a.kt",
            "@Suppress(\"detekt.MagicNumber\")",
            "detekt.MagicNumber",
        ),
        ("a.kt", "@Suppress(\"style\")", "style"),
        ("a.kt", "@kotlin.Suppress(\"MagicNumber\")", "MagicNumber"),
        ("a.rs", "#[allow(rust_2018_idioms)]", "rust_2018_idioms"),
        // After what could pass for a string or a regular expression.
        (
            "a.tsx",
            "const a = <F b={c} />; // eslint-disable-line no-debugger",
            "no-debugger",
        ),
        (
            "a.tsx",
            "<p>Don't</p>; // eslint-disable-line no-debugger",
            "no-debugger",
        ),
        ("a.yaml", "name: don't # gitleaks:allow", "*"),
        (
            "a.tsx",
            "const a = <a>https://x.y</a>; // eslint-disable-line no-debugger",
            "no-debugger",
        ),
        (
            "a.html",
            "<script>a(); // x</script>\n<!-- eslint-disable -->",
            "*",
        ),
        (
            "a.svelte",
            "<b onclick={() => {\n  // @ts-ignore\n  a(`${{}}`);\n}}>Don't</b>",
            "*",
        ),
        (
            "a.astro",
            "---\na();\n---\n<p>`Don't</p>\n{/* @ts-expect-error */}\n<A />",
            "*",
        ),
        (
            "a.svelte",
            "{#if a}<b>x</b>{/if}</p>\n<!-- eslint-disable -->",
            "*",
        ),
        (
            "a.svelte",
            "<p>src/* `files</p>\n<script>\n  // eslint-disable-next-line no-debugger\n</script>",
            "no-debugger",
        ),
    ] {
        let (warned, _) = new(&[(path, &format!("{line}\n"))]);
        let said = warned
            .iter()
            .any(|w| w.starts_with(&format!("{rule}@{path}:")));
        assert!(said, "{path} {line}: {warned:?}");
    }
}

#[test]
fn a_file_that_is_not_all_text_is_read_as_far_as_it_is() {
    let repo = synced(CONFIG, &[("b.ts", "b();\n")]);
    repo.git(&["switch", "-q", "main"]);
    std::fs::write(repo.path("a.py"), b"a = 1\nb = '\xe9'\nc = 1\n").unwrap();
    // A submodule named like a source file, whose commits are not here.
    std::fs::create_dir_all(repo.path("lib/chart.js")).unwrap();
    let submodule = |digit: char| {
        let entry = format!("160000,{},lib/chart.js", digit.to_string().repeat(40));
        repo.git(&["update-index", "--add", "--cacheinfo", &entry]);
    };
    submodule('a');
    repo.commit("chore: a");
    repo.git(&["switch", "-q", "-C", "change"]);
    std::fs::write(repo.path("a.py"), b"b = '\xe9'\nc = 1  # noqa\n").unwrap();
    repo.write("b.ts", "// @ts-ignore\nb();\n");
    submodule('b');
    repo.commit("refactor: a");
    let out = repo.fz(&["run", "--ci"]);
    assert!(out.ok, "{}\n{}", out.stdout, out.stderr);
    assert!(
        out.stdout
            .contains("in 2 places: every rule at a.py:2, every rule at b.ts:1"),
        "{}",
        out.stdout
    );
}
