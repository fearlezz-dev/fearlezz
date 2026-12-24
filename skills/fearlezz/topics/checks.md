# Writing a check

A check is any command that exits 0 on success. Fearlezz gives it `FEARLEZZ_OUT`, a folder for proof files, `FEARLEZZ_PORT`, a free port for a server it starts itself, and reads `$FEARLEZZ_OUT/proof.jsonl` (one JSON object per proof, with at least `kind` and `file`). The command sees only base env vars (PATH, HOME, TMPDIR, TERM, LANG, LC_ALL, USER, SHELL, and rustup's RUSTUP_TOOLCHAIN, RUSTUP_HOME, CARGO_HOME) plus those listed under `env`. Tools a project installs in `node_modules/.bin` or `.venv/bin` come first on PATH; a command that is not found fails the check with how to install it, and never makes it unstable. A passing result is reused while its inputs stay the same: by default every file outside `no_proof`, plus its command and env. `inputs` is an opt in speed hint: a check that sets it is keyed on those files only, so everything it reads must match them, or reuse will be wrong. It never decides whether a check is needed; every check is. In `inputs`, `test_files`, `flaky`, `flaky_tests` and `no_proof` a glob with a leading `!` takes back what earlier globs matched, and a later glob can match it again: the last glob that matches decides, as in `.gitignore`.

```toml
[check.tests]
run = "cargo test --no-fail-fast"
stage = "working"          # exploring, working, look, merge, or the project's own [stages] order
env = ["DATABASE_URL"]
# inputs = ["src/**", "Cargo.toml", "Cargo.lock"]   only to rerun less often
```

A check that needs two commands lists them as steps, each a plain command, never joined with `&&` or a pipe: `run = ["terraform init -backend=false", "terraform validate -json"]` runs them in order, the first that fails ends the check, and a reader of stdout reads only the last one's.

A check runs at the repository root. `dir = "shell"` runs it in that folder; `each = "Cargo.toml"` makes it one check per project folder holding that file (outside `no_proof`, and not inside another such folder; for Cargo.toml, any manifest no workspace above names a member, as Cargo decides): the root's keeps the check's name, one in a folder is `<check>/<folder>`, and `[check."clippy/shell"]` tunes that one alone. A folder's check reads every file until its own table names `inputs`, since the check's own `inputs` name the root project's files. The rust piece's checks have `each = "Cargo.toml"`, so a repository with several separate Cargo projects gets fmt, clippy and tests for each, and `setup sync` writes the lint tables into each project's Cargo.toml. A project folder that goes takes its checks with it; moving a check to another `dir` weakens the proof.

A check that needs a secret names it: `secrets = ["EVAL_API_KEY"]`. Fearlezz takes each name from its own environment when it is set there (CI's own tokens, such as `GH_TOKEN`, need no setup), and asks SecretSpec for the others (in the `[env] shell` and the check's folder, so the project's `secretspec.toml` and provider apply); it hands only those values to the check, and the provider's own token never reaches it. Never put a secret in `env` or a `.env` file. A value never shows in the check's log or files, where it reads `***` (also as JSON escapes it and line by line; pictures and values under 4 characters are left as they are). A secret may not be named like a variable every check gets (`PATH`, `FEARLEZZ_*`). A secret SecretSpec cannot give fails the check with the fix, without running it; in CI, give the job the provider's token (for 1Password, `OP_SERVICE_ACCOUNT_TOKEN`). Changing a check's `secrets` weakens the proof, as changing its `env` does.

A check too slow, costly or reliant on real infrastructure to run for each change gets `schedule = true`: no change needs it, `fearlezz --plan` lists it apart, and a scheduled workflow proves the default branch with it through `fearlezz run --ci --scheduled` (the action's `scheduled: true`, with `issue-on-failure: true` to open an issue when it fails). `fearlezz run <check>` still runs it by name while you work on it. Putting an existing check on a schedule weakens the proof, so ask the developer first.

Files that need no proof, such as prose, are declared once at the top of `fearlezz.toml`; an edit to them alone reruns no check. CI reads this list from the base branch, so add to it in a change of its own first:

```toml
no_proof = ["*.md", "docs/**"]
```
