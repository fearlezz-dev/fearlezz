# Rules

`[rule.<name>]` writes a project convention that tests cannot express. All rules together form the `rules` check, judged like other findings: only lines the change touched count, at the rule's `level` (gate, flag, hint, off). Each rule has `message`, and optionally `fix`, `why`, `files` and `skip` (globs), and exactly one of:

```toml
[rule.engine-frozen]
level = "gate"
changed = ["engine/**"]                  # the change may not touch these paths (deletes count)

[rule.screen-names]
level = "flag"
files = "lib/screens/**/*.dart"
name = "snake_case"                      # or kebab-case, PascalCase, camelCase, or a regex

[rule.widget-has-test]
level = "hint"
files = "lib/widgets/*.dart"
needs = "test/widgets/{stem}_test.dart"  # also {name} and {dir}

[rule.sops]
level = "gate"
encrypted = "sops"                       # every file a .sops.yaml path_regex names is encrypted, every value sops encrypts ciphertext

[rule.silent-fallback]
level = "gate"
message = "A failure becomes a default value."
[rule.silent-fallback.rust]              # one table per language, matched by ast-grep
any = ["$R.unwrap_or_default()", "$R.ok();"]   # or pattern = "...", or rule = {...} with utils
[[rule.silent-fallback.test]]
rust = { bad = "let x = r().unwrap_or_default();", good = "let x = r()?;" }
```

Code rules need `ast-grep` on the path (`pkgs.ast-grep` in devenv.nix). A rule test whose bad example no longer matches, or whose good one does, fails the check. A piece can ship rules; the project sets `off = true` or another `level`.
