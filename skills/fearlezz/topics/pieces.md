# Pieces and settings

`use` pulls in pieces of config with the same shape as `fearlezz.toml`. The project file wins field by field, so write only what changes; `off = true` drops a check a piece brings in.

`fearlezz setup show <piece>` prints a built in piece as shipped (its checks, `[env]`, settings); `fearlezz setup show <check>` prints a check as it resolves, after the pieces, `each` and your fields; with no name it prints the whole merged config. Each value is followed by the piece or file it came from, and each lint table is counted per level; add `--lints` for every level.

```toml
use = [
  "rust",                                  # built in: fmt, clippy, tests (also: dart, flutter, flutter-look, typescript: tsc, svelte: svelte-check in its place, biome, eslint, oxlint, prettier: a TypeScript project's linting and formatting, react, next, qwik, solid, vue: the rules of that framework, vitest, bun, node-test: a TypeScript project's tests, playwright, python, kotlin, go, go-race: the tests under the race detector at merge, envtest: Kubernetes binaries for an operator's tests, lua, devenv, agents, commits: Conventional Commits, actions: zizmor over GitHub workflows, safety: secret scanning with gitleaks where a leaked key on a changed line is a gate, trufflehog and betterleaks as other secret scanners, osv-scanner: vulnerable dependencies as flags)
  "./proof/screens.toml",                  # a file in this repo
  "github:acme/presets//web.toml@v1.2",    # someone's repo, pinned to a tag or commit
]

[check.tests]
stage = "look"

[check.clippy]
off = true
```

Repository pieces are pinned in `fearlezz.lock` (commit it). Commands on a developer machine add new pieces to it; on CI (`CI` set) a lock that does not match is an error. When a tag moves, every command stops until `fearlezz setup update` accepts it, wherever the piece is named. `fearlezz setup update [piece]` moves the repository pieces `fearlezz.toml` names to their newest release tag of the same major version (prereleases and other tag families are skipped), says when a higher major is out (change the tag by hand to take it) and lists every setting that changes; review that list before committing.

## Settings

Pieces carry tool settings (lint levels, analyzer rules, agent permissions) under `[settings.<tool>]`; the project overrides any field. `fearlezz setup sync` writes them into each tool's own file (`[workspace.lints]` in Cargo.toml, `analysis_options.yaml`, `.claude/settings.json`), and the `settings` check fails when a file drifts. Change settings in `fearlezz.toml`, never in the generated part of the tool's file; after changing them run `fearlezz setup sync`.

```toml
[settings.cargo-lints.clippy]
unwrap_used = "warn"       # tools: cargo-lints, dart-analysis, claude
```

`fearlezz setup sync` also writes the proof hooks: into `.claude/settings.json` for Claude Code, and into `.codex/hooks.json` and `.cursor/hooks.json` when the project has those folders. `[settings.hooks]` narrows it: `agents = ["claude", "cursor"]` writes those, `agents = []` none. The project's own hooks in those files stay, in their order, also on the events Fearlezz uses: a sync only puts back its own hook, one whose command does nothing but call `fearlezz setup hook` for that agent and event. A command that does more counts as the project's, so Fearlezz's stands beside it. An event whose list the config names itself (`[settings.claude.hooks]`) is written as the config says; once the config no longer names that event, its old hooks stay in the file until you take them out by hand. When such a file, its `hooks` or the list of an event Fearlezz uses has the wrong shape (text where a list belongs), a sync writes nothing, for any tool, and names the file and the key, as the `settings` check does; correct it by hand and sync again. Naming an event's list in the config replaces that list whatever its shape, never the whole file or its `hooks`. In the config, `hooks` of `[settings.claude]` must be a table and each event in it a list (an empty one is fine), or the sync stops the same way and names the key. The file is guarded only by a sync that writes hooks: one that writes just other `[settings.claude]` keys still replaces a file that is no object.

`fearlezz setup sync` also writes the agent skill, from the Fearlezz binary, into `.claude/skills/fearlezz/` and `.agents/skills/fearlezz/`, so it always matches the installed version. Commit both. `[settings.skill]` narrows it: `agents = ["claude"]` writes one copy, `agents = []` none.

## A starter

In a repository without `fearlezz.toml`, `fearlezz setup init` writes a starter: the built in pieces of the languages at its root, `no_proof` for prose, and `fearlezz = "<version>"`, the lowest Fearlezz the config needs. Run `fearlezz setup sync`, and land both on the base branch through their own pull request before other work builds on them. On GitHub, when no workflow proves with Fearlezz yet, ask the developer whether CI should send its proof to the proof host, then `fearlezz setup init --ci host` (or `--ci plain`, which also turns the host off with `[host] off = true`) writes `.github/workflows/proof.yml`, also beside a `fearlezz.toml` that is there; run `fearlezz setup sync` after. An older Fearlezz refuses the config and says which it needs; raise the pin when the config starts using something a newer Fearlezz added.

## Grow the proof

Proof that people can see should grow with the project. When setting up, or when a change makes a new kind of proof possible (a first UI screen, a new rendered output, a README that describes the UI), offer it to the developer, with `fearlezz say ask` or directly, and add it when they agree:

- A UI no check takes pictures of: `use = ["playwright"]` for a web app, `record` for a desktop window, `use = ["flutter-look"]` for a Flutter app, films for flows.
- Rendered output (kustomize, helm, terraform) no check keeps: write it into `$FEARLEZZ_OUT` and name it with `texts`.
- Checks that take stills and films while README.md shows none: `fearlezz setup showcase` prints the markup that shows each from its stable address, `https://fearlezz.seamlezz.net/showcase/<owner>/<repo>/<check>/<picture>` (Fearlezz's README, "Showcase media").

`fearlezz setup init` lists what the project could prove, one `could prove:` line each. While working, the `settings` check gives one as a hint when the change touches files of that kind; it never blocks, whatever level `[lints.fearlezz]` gives it. `[lints.fearlezz]` turns one off for the repository: `pictures`, `texts` or `readme-media` = `"off"`.
