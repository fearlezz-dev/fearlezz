---
name: fearlezz
description: Use when working in a repository that has a fearlezz.toml, to plan, run and show the proof a change needs before calling it done.
---

<!-- Written by `fearlezz setup sync` from the Fearlezz binary; edits are overwritten. -->

# Fearlezz

Fearlezz proves your work with the checks this project declares in `fearlezz.toml`, and keeps a journal of it per branch. The commands you need:

- `fearlezz` shows where the work stands.
- `fearlezz run` proves it.
- `fearlezz say` records what only you know.

They end with a `next:` line (errors and JSON aside), and many failures say their `fix:`. Follow them: they name the other commands when they matter.

## The loop

1. Work on a branch; its journal starts by itself. Before you build, run `fearlezz say asked "<what it is for>" "<part>" "<part>"`: at most five parts, each one thing that should change, in the developer's words. Show them that list and go on; no answer is needed.
2. When the change fixes a bug or adds behavior, add a test that fails without it. For a fix (a pull request title that starts with `fix:` or, before there is one, any commit that does) the last stage fails when the tests you changed pass without it too; a fix with no test at all only gets a warning, so add one.
3. Change the code and run `fearlezz run`, often: a check whose inputs did not change reuses its result.
4. When a check fails, read what it prints and its log, fix the cause and run again.
5. Once you know what shows a part, link it: `fearlezz say part 2 --by "<check>: <test or picture>"`. Never link something that does not show it.
6. Commit, and follow `next:` through the stages (`fearlezz run --stage <next>`).
7. `next: all proof is in: ready to merge` means done. Report that line, then open the pull request, not before (a draft may come sooner). Put the block `fearlezz --asked` prints in its description.
8. With the pull request open, run `fearlezz --wait` in the background, with the longest time limit your harness gives a command, and end your turn. It ends when the pull request needs the developer or you, or after about two hours. Do what it says, then start the command its `next:` line gives, each time, also after a push. In T3 Code read `review` first.

## Rules

- Only `fearlezz run` is proof. Run a heavy tool by hand (tests, a build) as `fearlezz run -- <command>`, so it waits its turn on a busy machine; it is quick feedback and proves nothing.
- Never weaken proof to get green: in `fearlezz.toml`, a check turned off or running another command, one that stops counting its tests or findings or takes fewer pictures, a lower rule or lint, or a wider `no_proof` or flaky list fails as `weakens ...` against the base branch. Deleting or skipping a test only warns, so never do that to get green either. When it must change, ask the developer; once they agree, open a draft pull request, where an admin decides on it. More of what weakens it is in `base`.
- `unstable` means the same inputs both passed and failed: the check is flaky or reads something it does not declare. Fix that; never rerun until it is green.
- Findings: fix every `gate`, fix a `flag` unless you have a reason not to, and keep a `hint` only when you can say why.
- Changed pictures and texts never hold the work. Read the before and after files `fearlezz run` names, fix what you did not intend, and leave the rest to a person on the pull request.
- `What this proof does not show` never blocks. Add the test it asks for when one can show the change; else tell the developer what is not shown.
- When only the developer can decide, run `fearlezz say ask "<question>"` and stop. With the first rough version of something people see, ask early and show it: `--show <picture or address of the running app>`. Give them the link, never open it to the network yourself, and until they answer change nothing they are looking at.
- Leave `fearlezz say note "<one line>"` at turning points, so whoever catches up later knows why.
- When a hook stops you, do what its message says; never work around it. Merging past the required checks (`gh pr merge --admin`) is for the developer, and `fearlezz run --release` only for when they ask for the release.
- `wait <check>: ...` means another run holds what it needs. Let it wait, with `fearlezz run` in the background, and never stop what it waits behind.
- Never start or stop the project's services yourself; Fearlezz does.
- Never set a `FEARLEZZ_` variable to change how Fearlezz runs: those are the developer's choices for their machine.

## More, when you need it

`fearlezz setup guide <topic>` prints one topic. Read it before you touch that part or when a line of Fearlezz's is not clear, not up front.

| Topic | Read it to |
| --- | --- |
| `ask` | say what was asked and link what shows it, ask with a picture or the running app |
| `status` | see other work and older results, go back a stage, act on `update:` and `workaround:` lines |
| `checks` | add or change a check: its command, inputs, secrets, folder, schedule |
| `tests` | count tests, name the failed ones, handle flaky and lost tests |
| `red-before-green` | show that a test fails without the change, read `What this proof does not show` |
| `coverage` | find changed lines no test ran |
| `findings` | read a linter's output, set lint levels |
| `rules` | write a project convention as a check |
| `pictures` | take stills and films of a UI and compare them |
| `recording` | record an app's window, an iOS simulator or a Linux display |
| `texts` | show rendered output, prove generated code is up to date |
| `review` | read a person's notes on the proof host, wait on a pull request |
| `pieces` | use, tune or update shared config and tool settings, offer proof for a first screen or a new kind of output |
| `env` | give checks a toolchain, a database or other services, a preview deploy |
| `queue` | understand `wait ...` lines, run a heavy tool by hand, let a quick check skip the queue, run a check alone |
| `base` | know what a change is compared with, and what weakens the proof |
| `ci` | know what CI proves and what is `left to CI`, choose a check's platforms with `on` |
| `release` | publish a release and see that it landed |

`fearlezz setup guide` with no topic prints how to set Fearlezz up in a project that does not have it yet.
