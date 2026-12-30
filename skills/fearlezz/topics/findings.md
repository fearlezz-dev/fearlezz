# Findings and lint levels

A check with `findings` reports problems at file and line. Only findings on lines this change added or changed count (old code never blocks new work); compile errors count anywhere, and so does a SARIF result that blocks and names no file, since it is on no line. `gate` means this must never happen and fails the check; `flag` means there is little or no reason for it, so fix it unless you have one; `hint` means there can be a good reason, so look at it again and keep it only when you can say why. `fearlezz run` and `fearlezz` list them with the fix; fix every gate before moving on.

```toml
[check.clippy]
run = "cargo clippy --all-targets --quiet --message-format=json"
stage = "working"
findings = "cargo"     # or "dart" (dart analyze --format=machine), "eslint" (eslint --format json), "terraform" (terraform or tofu validate -json), "yamllint" (yamllint -f parsable), "sarif" (stdout or $FEARLEZZ_OUT/findings.sarif), or "jsonl"
# findings = { read = "sarif", on = "everywhere" }   to count old findings too
# findings = { read = "sarif", level = "gate", fix = "..." }   for a tool whose results carry no level or fix
# findings = { read = "sarif", exits = [2] }   for a tool that ends with 2 when it found problems, not 1
# findings = { read = "sarif", silent = false }   for a tool that writes its report also when it found nothing
```

A tool that fails with an exit code that does not mean it found problems has crashed, and the check fails, whatever it reported before: it may not have looked at everything. Each reader knows its tools' codes (1 for most, 1 to 3 for `dart`, 101 for `cargo` while its build failed); `exits` replaces them, so list every code the tool ends with for problems. Findings explain only the exit of the last step, when that step reported them and never when its `record` failed, so give the tool that reports findings a check of its own: joined to another command with `&&`, also with a plain `|| exit 1` at the end, its exit for an old finding keeps the other from running, and the check fails; in a script that joins them another way (`;`, two lines, any other `||`, `if`), Fearlezz cannot tell whose exit it is, and the check may pass. An `|| exit 1` after such a tool also turns the code of a crash into one for problems, so leave it out. Never add an exit code to get past a crash: naming more exit codes weakens the proof.

A report Fearlezz cannot read fails the check too, however well the tool ended: text that is not the format `findings` names, JSON of another shape, or a line that breaks off. The findings it could read are still listed. Make the command leave only the report where its reader looks: a script runner's header (`npm run` without `--silent`) or a shell's greeting on stdout before the JSON makes it unreadable. Lines for people among the messages of `cargo`, `dart`, `svelte` and `yamllint` are fine.

A tool that writes a report also when it finds nothing must leave one, or the check fails, since it may not have looked at anything: ESLint's JSON, the document of `validate -json`, cargo's `build-finished` message, svelte-check's `COMPLETED` line, and the SARIF of every built in piece. `dart analyze` and `yamllint` print nothing when all is well, so their silence passes. Any tool may write SARIF or jsonl, so there a missing or empty report passes, as do words on stdout from a tool whose command names `findings.sarif` and that wrote none, unless the check says `silent = false`; say it for a tool that always writes one (for `jsonl` the file must be there, empty or not). When a tool that must leave a report left none, look where it wrote it, or whether it ran at all. `silent = true` lets a tool leave none; on a check that is there it weakens the proof, so ask the developer.

`jsonl` reads `$FEARLEZZ_OUT/findings.jsonl`, one object per line: `file`, `line`, `level` (gate, flag, hint), `message`, and optionally `end_line`, `rule`, `fix`, `why`, `anywhere`.

## Lint levels

Pieces decide every lint rule once under `[lints.<tool>]` (tools: clippy, rustc, dart, biome, eslint, ruff, ktlint, detekt, golangci, coverage, fearlezz) as `gate`, `flag`, `hint` or `off`; the project overrides any rule. A check names the tables its findings use, and each finding gets its rule's level; an off rule is never reported. `fearlezz setup sync` turns the rules on or off in the tool's own file: Cargo.toml, analysis_options.yaml, biome.json, eslint.fearlezz.mjs (spread it into eslint.config.* after the plugin configs), ruff.toml, a marked block in .editorconfig (ktlint), config/detekt/detekt.yml, .golangci.yml. When the project already keeps a tool's config in another file that tool reads first (biome.jsonc, .ruff.toml, pyproject.toml with `[tool.ruff]`, .golangci.yaml), sync writes into that file instead of adding one that shadows it.

```toml
[check.clippy]
findings = { read = "cargo", lints = ["clippy", "rustc"] }

[lints.clippy]
wildcard_imports = "hint"
```
