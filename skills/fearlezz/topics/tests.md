# Test counts

A check that runs tests says where its runner reports how many ran, with `tests`. A run of zero tests fails the check, as does a run with no count, so a filter that matches nothing or a runner that found no tests cannot pass. A JUnit report that breaks off or is not UTF-8 fails it too, since a test nobody could read may have failed. CI shows each count. Every language piece sets it, so a project only writes `tests` when it changes its test runner.

```toml
tests = "junit"                                   # the JUnit report in $FEARLEZZ_OUT/junit.xml
tests = { junit = "**/build/test-results/*.xml" } # JUnit reports anywhere this run wrote them
tests = { count = 'test result: \w+\. (\d+) passed; (\d+) failed' }  # numbers a pattern captures in the output, or one per match
tests = { count = '...', failed = '(?m)^---- (.+?) stdout ----$' }    # and each failed test's name, its first capture
tests = { count = '...', failed = '...', passed = '(?m)^test (.+?) \.\.\. ok$' }  # and each passed test's name; with both, red before green names tests
tests = { count = '...', passed = '...', skipped = '(?m)^test (.+?) \.\.\. ignored' }  # and each skipped test's name, told apart from a lost one
```

When any test could print a line that looks like a failure, capture the name as `(?P<listed>...)` instead: it counts only below a line `failures:`, and only when a list of failures further on has it too (another line `failures:`, with each name behind four spaces right below it). The rust piece reads `libtest-mimic` (tests with `harness = false`) that way, beside cargo's own tests. Two things a test prints are still taken for the runner's: the output of another failed run with its list, whose failures are then named too and fail the check (one of the same name can take the place of the test's own reason), and in a failure's message the heading of a test that fails after it, which gets the rest of that message.

A test that passed on the base commit and no longer runs is told only when the reader names every test it counts: `passed` and `failed` together match exactly as many tests as `count`. It is read from a pass of the base commit that is there already (the base branch's CI proof when the proof is split over CI jobs, an earlier result on this machine otherwise), so when nothing is said and there is no such pass, no one looked.

Only reports written by the run count, so an old report never passes for a new run.

A failed check names each test that failed, from its JUnit reports or its `failed` pattern, in `fearlezz run` (`failed: <name>`), the job summary and on the proof host; a test named as failed fails the check even when the runner exits 0. A runner that reruns a failed test (Playwright with `includeRetries` on its junit reporter, cargo nextest, Maven) writes each failed attempt as `<flakyFailure>` or `<flakyError>`. A test that passed only on a rerun fails the check like a failure (`flaky: <name> (failed, then passed on a rerun)`): find why it is flaky and fix it. Only with the developer's OK, `flaky_tests = ["<name or glob>"]` on the check (a glob's `*` stops at `/`) lets it pass on a rerun, shown apart; it weakens the proof.
