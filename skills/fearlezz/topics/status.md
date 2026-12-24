# Seeing the work and its stages

- `fearlezz`: this journal in 12 lines or fewer.
- `fearlezz --asked`: what was asked, where each part stands, and the block for the pull request.
- `fearlezz --all`: every journal, most urgent first.
- `fearlezz --since 2h`: what happened since a moment.
- `fearlezz --check <check>`: the latest result, with its proof folder.
- `update: ...` in `fearlezz` or at a session start: a newer Fearlezz is out, or the proof host no longer takes this one. Update it the way this machine installed it and tell the developer; the pin in `fearlezz.toml` moves only when the config needs a newer Fearlezz. `FEARLEZZ_NO_UPDATE_CHECK=1` turns the daily check off on a machine; that is the developer's choice, so never set it yourself.
- `workaround: ...` in `fearlezz` or at a session start: a file names a change this Fearlezz has, so what works around it may go. When you work around Fearlezz in a project, name the change you wait for in a comment beside it, `fearlezz#` and the number of its pull request, so it is found later (only a change Fearlezz's changelog lists is, which most fixes and features are). Remove it only once CI and every machine run the version it names (raise the pin in `fearlezz.toml` in the same change), and tell the developer. Markdown files are not searched.

## Stages

- `fearlezz --plan` shows the checks per stage and where each stands; any change needs every check not on a schedule.
- `fearlezz run` runs the checks due in the current stage. A check whose inputs did not change reuses its earlier result, so run it often. When the project gives exploring no checks, the first run goes on to the first stage that has some.
- `fearlezz run --stage <next>` when the stage's proof is in. Going back is fine: `fearlezz run --stage working --no-run --reason "<why>"`.
- The last stage takes over what this work already passed on the same inputs, one `reused` line per check saying from when, and runs the rest (always the checks that need services or the preview, and all of them for a pull request from a fork or when `gh` was not signed in or `origin` is not plainly on GitHub). `next: all proof is in: ready to merge` means done; it needs every check green and everything committed. Changed pictures never hold it: the last stage says how many changed, and a person reviews them on the pull request. Until then the run exits non-zero.
- A run counts only for the inputs it ran on. Any edit to them makes the check stale again.
