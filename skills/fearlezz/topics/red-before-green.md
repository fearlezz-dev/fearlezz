# Red before green

`test_files` names which files are a check's tests; the language pieces set them (Rust only for `tests` folders, since unit tests inside `src` cannot be split from the code). A check takes only those in the folder it runs in, and a copy of an `each` check leaves out the projects its other copies run, so the root's copy is never judged on a nested project's tests. When the change touches some of them, the final stage and CI run the check again on the base commit with the change's test files laid over it:

- `red before green <check>`: it fails there and passes here. A check whose reader names the tests that passed (JUnit, or a `passed` pattern, as the rust piece has) names the tests that failed there; a test that does not build there counts as failing, and says so.
- `not red before green <check>`: it passes there too, naming the change's tests that passed on both when a JUnit report says which file each is from.
- `the base already fails`: it fails there without the change's test files too, so failing there shows nothing.

The change is a fix when its pull request title starts with `fix:`; the title decides, so a `feat:` title with an interim `fix:` commit is no fix. Locally the title is that of the branch's open pull request, which Fearlezz asks `gh` for when `origin` is on GitHub (kept a minute). Without one (no `gh`, no sign in, offline, or no pull request yet), any of its commits since the base starting with `fix:` makes it one; uncommitted work with no commits of its own is not one yet. The run names what decided, as `red before green: the pull request title is "fix: ..."`, or, without a title, the commit and why there is no title (`(no pull request title: gh is not installed)`); `red before green not needed: ...` likewise. Then one check whose tests fail on the base commit shows the fix, whatever the other checks show. When none does, each check whose tests pass there too, or that cannot run there (which decides nothing), holds it: the final stage's run fails, `fearlezz` does not say ready, and the commit is not proven. Change a test so it fails without the fix. A proof split over CI legs judges this once, in the gate, over every leg: each leg records what its own checks showed, so a test only one platform runs shows the fix from that platform's leg, as long as a check there names it in `test_files`. The verdict holds for one base commit: after a rebase, `fearlezz` asks for a run before it says ready again, and the same goes for the look.

```toml
[check.tests]
test_files = ["tests/**"]
```

A proof can pass and still leave something open. The final stage and CI say it in one block, `What this proof does not show`, in the terminal and the job summary: a fix or a feature (`feat:`) whose changed tests do not show it (they pass on the base commit too, could not run there, or, for a fix, do not build there), one that touches code but no test, new or changed pictures with nothing on them, tests that passed on the base commit and no longer run or are skipped now, a new comment or attribute that silences a lint rule that blocks or every rule (`#[allow]`, `eslint-disable`, `@ts-ignore`, `noqa`), and a check that did not run. It never blocks, and it says nothing of a claim another check may still show: one that failed or is new, one whose base already fails, or, in a run of named checks, the ones left out. A changed or new picture or text also keeps it silent, since a person sees the change there; a new blank one does not. A written reason does not take a suppression off the list: fix what the rule finds, or say in the pull request why it has to stay silent; new suppressions of other rules are only listed. Add the test it asks for when one can show the change; else tell the developer what is not shown.

```
passed go-test  2.8 s  2 tests  go test -v ./...
red before green go-test: sum_test.go fails on the base commit and passes here
  log on the base: .../output.log
```
