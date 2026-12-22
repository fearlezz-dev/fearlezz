//! `fearlezz setup init`: the starter `fearlezz.toml` for a repository that has none, from the
//! languages the files at its root show (Rust and Dart also from projects in folders), the
//! frameworks its package.json depends on, and the infrastructure tools its files show.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context as _, Result, bail};
use clap::ValueEnum;

use crate::config::FILE;

/// Each built in piece and the files at a repository's root that show its language, in the
/// order the starter names them. devenv comes first: it gives the others their toolchain.
/// The pieces name their checks after their tools, so any of them combine.
const MARKERS: &[(&str, &[&str])] = &[
    ("devenv", &["devenv.nix"]),
    ("rust", &["Cargo.toml"]),
    ("typescript", &["package.json"]),
    (
        "python",
        &["pyproject.toml", "setup.py", "requirements.txt"],
    ),
    ("go", &["go.mod"]),
    (
        "kotlin",
        &[
            "settings.gradle.kts",
            "settings.gradle",
            "build.gradle.kts",
            "build.gradle",
        ],
    ),
    // A Dart package or a Flutter app; `refine` tells which.
    ("flutter", &["pubspec.yaml"]),
    ("lua", &["stylua.toml", ".stylua.toml"]),
    // A folder, not a file: zizmor audits the workflows GitHub runs.
    ("actions", &[".github/workflows"]),
];

/// The framework pieces and the packages in package.json that show each, in the order the
/// starter names them, after the linters: Biome and oxlint run every rule they are given, so a
/// framework's rules come only with its piece. A Next app depends on react too, and gets both.
const FRAMEWORKS: &[(&str, &[&str])] = &[
    ("react", &["react"]),
    ("next", &["next"]),
    ("qwik", &["@builder.io/qwik", "@qwik.dev/core"]),
    ("solid", &["solid-js"]),
    ("vue", &["vue"]),
];

/// The framework pieces whose packages `package.json` in `root` depends on. The settings check
/// names one whose rules a project lacks.
pub(crate) fn frameworks(root: &Path) -> Vec<&'static str> {
    let depends = depends(root);
    FRAMEWORKS
        .iter()
        .filter(|(_, packages)| packages.iter().any(|p| depends(p)))
        .map(|(piece, _)| *piece)
        .collect()
}

/// The pieces of the linters and formatters other than Biome, and the package in package.json
/// that shows each, in the order the starter names them.
const TOOLS: &[(&str, &str)] = &[
    ("eslint", "eslint"),
    ("oxlint", "oxlint"),
    ("prettier", "prettier"),
];

/// The pieces a TypeScript project in `root` gets after `typescript`: the linters and
/// formatters package.json depends on, or Biome when it names Biome or none of them; the
/// pieces of its frameworks, when Biome or oxlint lints; then its test runner's.
fn javascript(root: &Path) -> Vec<&'static str> {
    let depends = depends(root);
    let tools: Vec<&'static str> = TOOLS
        .iter()
        .filter(|(_, package)| depends(package))
        .map(|(piece, _)| *piece)
        .collect();
    let biome = depends("@biomejs/biome") || tools.is_empty();
    // The framework pieces hold the rules of Biome and oxlint, so either brings them.
    let frameworks = if biome || tools.contains(&"oxlint") {
        frameworks(root)
    } else {
        Vec::new()
    };
    biome
        .then_some("biome")
        .into_iter()
        .chain(tools)
        .chain(frameworks)
        .chain(runner(root))
        .collect()
}

/// The piece of the test runner a TypeScript project in `root` uses: Vitest when package.json
/// depends on it, as a Bun project running Vitest does; otherwise Node's own runner when the
/// test script runs it; otherwise Bun's own runner when a Bun lockfile shows Bun; none without
/// a sign of one.
fn runner(root: &Path) -> Option<&'static str> {
    if depends(root)("vitest") {
        Some("vitest")
    } else if node_test(root) {
        Some("node-test")
    } else if ["bun.lock", "bun.lockb"]
        .iter()
        .any(|f| root.join(f).exists())
    {
        Some("bun")
    } else {
        None
    }
}

/// The piece a marker's language takes in `root`, shown by `file`: svelte (svelte-check in
/// place of tsc) for a SvelteKit project, dart for a pubspec.yaml without Flutter.
fn refine(root: &Path, piece: &'static str, file: &str) -> &'static str {
    match piece {
        // The piece runs `svelte-kit sync` first; a Svelte app without SvelteKit keeps tsc.
        "typescript" if depends(root)("@sveltejs/kit") => "svelte",
        "flutter" if flutter_app(root.join(file).parent().unwrap_or(root)) => "flutter",
        "flutter" => "dart",
        _ => piece,
    }
}

/// The file that marks a Dart package or Flutter app.
const PUBSPEC: &str = "pubspec.yaml";

/// Whether pubspec.yaml in the folder `dir` is a Flutter app's: it depends on the Flutter SDK.
fn flutter_app(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join(PUBSPEC)).is_ok_and(|pubspec| {
        pubspec
            .lines()
            .any(|line| line.trim().replace(' ', "") == "sdk:flutter")
    })
}

/// The folders of the Flutter apps in `root`, with `files` (every file git lists), `.` for
/// the root first: each folder whose pubspec.yaml depends on the Flutter SDK, also one inside
/// another Dart project, as a workspace member or a plugin's example app is.
pub(crate) fn flutter_apps(root: &Path, files: &[String]) -> Vec<String> {
    let suffix = format!("/{PUBSPEC}");
    let mut apps: Vec<String> = files
        .iter()
        .filter_map(|f| {
            if f == PUBSPEC {
                Some(".".to_string())
            } else {
                f.strip_suffix(&suffix).map(String::from)
            }
        })
        .filter(|folder| flutter_app(&root.join(folder)))
        .collect();
    apps.sort();
    apps.dedup();
    apps
}

/// The pubspec.yaml that shows Dart or Flutter in `root`: a Flutter app's wherever it is,
/// since one makes the piece flutter; else the root's; else the first project folder's.
fn pubspec(root: &Path, files: &[String]) -> Option<String> {
    let none = crate::config::Globs::none();
    let folder = flutter_apps(root, files)
        .into_iter()
        .next()
        .or_else(|| root.join(PUBSPEC).exists().then(|| ".".to_string()))
        .or_else(|| {
            crate::config::projects(root, files, PUBSPEC, &none)
                .into_iter()
                .next()
        })?;
    Some(if folder == "." {
        PUBSPEC.to_string()
    } else {
        format!("{folder}/{PUBSPEC}")
    })
}

/// Whether go.mod in `root` requires `module`.
fn go_requires(root: &Path, module: &str) -> bool {
    std::fs::read_to_string(root.join("go.mod")).is_ok_and(|text| {
        text.lines().any(|line| {
            let line = line.trim().trim_start_matches("require").trim();
            line.split_whitespace().next() == Some(module)
        })
    })
}

/// Whether package.json's test script runs Node's own test runner (`node --test`, also with
/// options such as a loader before `--test`).
fn node_test(root: &Path) -> bool {
    let Some(json) = package_json(root) else {
        return false;
    };
    json.pointer("/scripts/test")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|script| {
            let mut words = script.split_whitespace();
            words.next() == Some("node") && words.any(|w| w == "--test")
        })
}

/// `package.json` in `root` as JSON; none when it is missing or not JSON.
fn package_json(root: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(root.join("package.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// Whether `package.json` in `root` depends on a package (its dependencies or
/// devDependencies). A file that cannot be read as JSON depends on none.
pub(crate) fn depends(root: &Path) -> impl Fn(&str) -> bool {
    let json = package_json(root);
    move |package| {
        json.as_ref().is_some_and(|json| {
            ["dependencies", "devDependencies"]
                .iter()
                .any(|key| json.get(key).and_then(|d| d.get(package)).is_some())
        })
    }
}

/// The piece every project gets, whatever it is written in: a leaked credential is never
/// acceptable. Last in the starter, after the pieces that give the others their toolchain.
const SAFETY: &str = "safety";

/// Prose needs no proof. Written from the first commit on, so the base branch already has it
/// when the first change to docs alone comes.
const NO_PROOF: &str = r#"no_proof = ["*.md", "docs/**"]"#;

/// A piece `init` used and the file that showed it (at the root, or a Cargo project's in a
/// folder), none for a piece every project gets.
pub(crate) struct Found {
    pub piece: &'static str,
    pub file: Option<String>,
}

impl std::fmt::Display for Found {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.file {
            Some(file) => write!(f, "{} ({file})", self.piece),
            None => write!(f, "{} (every project)", self.piece),
        }
    }
}

/// Writes the starter `fearlezz.toml` in `root`, never over one that is there, and returns
/// the pieces it used.
pub(crate) fn init(root: &Path) -> Result<Vec<Found>> {
    let path = root.join(FILE);
    if path.exists() {
        bail!(
            "{} already has a fearlezz.toml; change it by hand, or move it away to start over",
            root.display()
        );
    }
    // The rust, dart and flutter pieces' checks run in every project folder (`each`), so one
    // below the root shows its language too, as an app with a native shell and a sandbox in
    // their own folders has, or a Flutter app in its own folder.
    let files = crate::git::Git::discover(root)
        .and_then(|git| git.files())
        .unwrap_or_default();
    let below = |piece: &str| -> Option<String> {
        if piece != "rust" {
            return None;
        }
        let none = crate::config::Globs::none();
        let folder = crate::config::projects(root, &files, "Cargo.toml", &none)
            .into_iter()
            .next()?;
        Some(format!("{folder}/Cargo.toml"))
    };
    let found: Vec<Found> = MARKERS
        .iter()
        .filter_map(|(piece, markers)| {
            let file = if *piece == "flutter" {
                pubspec(root, &files)?
            } else {
                markers
                    .iter()
                    .find(|f| root.join(f).exists())
                    .map(|f| (*f).to_string())
                    .or_else(|| below(piece))?
            };
            Some((*piece, file))
        })
        .flat_map(|(piece, file)| {
            // A TypeScript project also gets its linters', formatters' and test runner's pieces,
            // a Go operator envtest.
            let more = if piece == "typescript" {
                javascript(root)
            } else if piece == "go" && go_requires(root, "sigs.k8s.io/controller-runtime") {
                // An operator's controller tests run against envtest's API server.
                vec!["envtest"]
            } else {
                Vec::new()
            };
            let piece = refine(root, piece, &file);
            std::iter::once(piece).chain(more).map(move |piece| Found {
                piece,
                file: Some(file.clone()),
            })
        })
        .chain(infra(root, &files))
        .chain([Found {
            piece: SAFETY,
            file: None,
        }])
        .collect();
    std::fs::write(&path, starter(&found)?)
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(found)
}

/// The infrastructure pieces, after the languages, each from a file its tool reads anywhere
/// in the repository: the kustomize, helm and terraform checks run in every folder that has
/// one (`each`). A Flux repository gets flux instead of kustomize, since flate renders every
/// Kustomization; a lockfile naming OpenTofu's registry gets opentofu instead of terraform.
fn infra(root: &Path, files: &[String]) -> Vec<Found> {
    let none = crate::config::Globs::none();
    let first = |marker: &str| -> Option<String> {
        let folder = crate::config::projects(root, files, marker, &none)
            .into_iter()
            .next()?;
        Some(if folder == "." {
            marker.to_string()
        } else {
            format!("{folder}/{marker}")
        })
    };
    let at_root = |names: &[&str]| {
        names
            .iter()
            .find(|n| root.join(n).exists())
            .map(|n| (*n).to_string())
    };
    let flux = ["gotk-sync.yaml", "gotk-components.yaml"]
        .iter()
        .find_map(|m| first(m));
    let lock = first(".terraform.lock.hcl");
    let tofu = lock.as_ref().is_some_and(|l| {
        std::fs::read_to_string(root.join(l)).is_ok_and(|t| t.contains("registry.opentofu.org"))
    });
    [
        ("nix", at_root(&["flake.nix"])),
        ("flux", flux.clone()),
        (
            "kustomize",
            flux.is_none()
                .then(|| first("kustomization.yaml"))
                .flatten(),
        ),
        ("helm", first("Chart.yaml")),
        (if tofu { "opentofu" } else { "terraform" }, lock),
        (
            "yamllint",
            at_root(&[".yamllint", ".yamllint.yaml", ".yamllint.yml"]),
        ),
        ("sops", first(".sops.yaml")),
    ]
    .into_iter()
    .filter_map(|(piece, file)| {
        Some(Found {
            piece,
            file: Some(file?),
        })
    })
    .collect()
}

fn starter(found: &[Found]) -> Result<String, std::fmt::Error> {
    let mut text = String::from(
        "# The proof this project's changes need. `fearlezz --plan` shows where each check stands;\n\
         # the agent skill (`fearlezz setup sync` writes it) explains the rest.\n\n",
    );
    if found.iter().all(|p| p.file.is_none()) {
        text.push_str(
            "# No language was found. Declare each check: a command that exits 0 on success.\n\
             # [check.tests]\n\
             # run = \"make test\"\n\
             # stage = \"working\"\n\n",
        );
    }
    let names: Vec<String> = found.iter().map(|p| format!("\"{}\"", p.piece)).collect();
    writeln!(
        text,
        "# The lowest Fearlezz this config needs; an older one refuses it. Raise it when the\n\
         # config uses something a newer Fearlezz added.\n\
         fearlezz = \"{}\"\n",
        crate::version::release()
    )?;
    writeln!(
        text,
        "# Built in pieces; override any field below, or drop a check with `off = true`.\n\
         # `safety` scans for leaked secrets with gitleaks; pick `trufflehog` or `betterleaks`\n\
         # instead, or add `osv-scanner` for vulnerable dependencies.\n\
         use = [{}]\n",
        names.join(", ")
    )?;
    writeln!(text, "{NO_PROOF}")?;
    Ok(text)
}

/// The workflow `setup init --ci` writes.
pub(crate) const WORKFLOW: &str = ".github/workflows/proof.yml";

/// What CI does with its proof: `host` also sends it to the proof host, for its page and
/// review; `plain` only proves, writing nothing anywhere but the job's own summary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum Ci {
    Host,
    Plain,
}

/// The workflow under `.github/workflows` in `root` that already proves with Fearlezz (its
/// action or `fearlezz run --ci`), if any.
pub(crate) fn proving_workflow(root: &Path) -> Option<String> {
    let dir = root.join(".github/workflows");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| crate::files::has_extension(n, &["yml", "yaml"]))
        .collect();
    names.sort();
    names.into_iter().find_map(|name| {
        let text = std::fs::read_to_string(dir.join(&name)).ok()?;
        (text.contains("fearlezz-dev/fearlezz@") || text.contains("fearlezz run --ci"))
            .then(|| format!(".github/workflows/{name}"))
    })
}

/// Refuses to write the proof workflow in `root` over one that is there, or beside a workflow
/// that already proves with Fearlezz.
pub(crate) fn may_write_workflow(root: &Path) -> Result<()> {
    if root.join(WORKFLOW).exists() {
        bail!("{WORKFLOW} is already there; change it by hand, or move it away and run this again");
    }
    if let Some(proving) = proving_workflow(root) {
        bail!(
            "{proving} already proves with Fearlezz; change it by hand, or move it away and run \
             this again"
        );
    }
    Ok(())
}

/// Writes the proof workflow in `root` for pull requests to and pushes on `base`, when
/// [`may_write_workflow`] allows it.
pub(crate) fn workflow(root: &Path, ci: Ci, base: &str) -> Result<()> {
    may_write_workflow(root)?;
    let path = root.join(WORKFLOW);
    let host = if ci == Ci::Host {
        "  # The proof page and review need this and the Fearlezz GitHub App installed; without\n  \
         # either, CI still proves the commit but sends nothing and shows no page.\n  \
         id-token: write\n"
    } else {
        ""
    };
    // The action installs Nix and devenv first when the checks run in a devenv shell.
    let devenv = if root.join("devenv.nix").exists() {
        "        with:\n          devenv: true\n"
    } else {
        ""
    };
    let text = format!(
        "# Written by `fearlezz setup init`: proves every pull request and push with the checks\n\
         # in fearlezz.toml. Make its `proof` job a required check of {base}.\n\
         name: proof\n\
         on:\n  \
         pull_request:\n    \
         # edited: a title that starts with fix: makes the change a fix, which needs red before green.\n    \
         types: [opened, synchronize, reopened, edited]\n  \
         push:\n    \
         branches: [{base}]\n\
         permissions:\n  \
         contents: read\n\
         {host}\
         jobs:\n  \
         proof:\n    \
         runs-on: ubuntu-latest\n    \
         # A newer push to a pull request cancels the run of the one before it, as a new title or\n    \
         # base does; a new description waits for it. Each push to {base} is proven to its end.\n    \
         concurrency:\n      \
         group: proof-${{{{ github.event.pull_request.number || github.ref }}}}\n      \
         cancel-in-progress: ${{{{ github.event_name == 'pull_request' && (github.event.action != 'edited' || github.event.changes.title != null || github.event.changes.base != null) }}}}\n    \
         steps:\n      \
         - uses: actions/checkout@v5\n        \
         with:\n          \
         # The proof compares the change with its base branch.\n          \
         fetch-depth: 0\n          \
         persist-credentials: false\n      \
         - uses: fearlezz-dev/fearlezz@v0\n\
         {devenv}"
    );
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
}

/// Turns the proof host off in `fearlezz.toml` in `root` (`[host] off = true`), for a
/// repository whose CI only proves, keeping everything else as written. Whether it changed
/// the file: one that turns the host off already is left alone.
pub(crate) fn host_off(root: &Path) -> Result<bool> {
    let path = root.join(FILE);
    let text = std::fs::read_to_string(&path).with_context(|| format!("reading {FILE}"))?;
    let mut doc: toml_edit::DocumentMut = text
        .parse()
        .with_context(|| format!("{FILE} is not valid TOML"))?;
    let new = match doc
        .get_mut("host")
        .and_then(toml_edit::Item::as_table_like_mut)
    {
        Some(host) if host.get("off").and_then(toml_edit::Item::as_bool) == Some(true) => {
            return Ok(false);
        }
        Some(host) => {
            host.insert("off", toml_edit::value(true));
            doc.to_string()
        }
        None => {
            let gap = if text.is_empty() || text.ends_with("\n\n") {
                ""
            } else if text.ends_with('\n') {
                "\n"
            } else {
                "\n\n"
            };
            format!(
                "{text}{gap}# CI only proves (setup init --ci plain): nothing is sent to the proof \
                 host.\n[host]\noff = true\n"
            )
        }
    };
    std::fs::write(&path, new).with_context(|| format!("writing {FILE}"))?;
    Ok(true)
}
