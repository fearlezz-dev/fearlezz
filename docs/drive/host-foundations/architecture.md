# Fable's architecture counsel (2026-12-01), condensed

Agent session tracking was dropped on 2026-12-22 and is removed, so what this file says of the Space DO, `fearlezz-track`, the companion and what builds on them is history, not a plan.

## One idea
Two Durable Objects with their own SQLite are the write authority:
- Repo DO, one per GitHub repository id: GitHub mirror (pulls, branches, workflow runs, attempts, jobs with version guards), proofs (works, runs, checks, files, verdicts, accepts, notes), review derivation, outbox to GitHub, `due` scheduler on alarms.
- Space DO, one per GitHub account id (person or organization): efforts, links, waits, sessions, session_efforts, attachments, facts, spans and daily rollups, cards and stubs, notifications.
- D1 shrinks to a global directory: people, web sessions, CLI tokens, spaces, memberships, repos (by id), readable, shares.
Reason: apply fact, derive, queue publish, push live patch in one local transaction; today one write is about twenty sequential D1 queries and a failed derive or publish is lost.

## Components
- `fearlezz-track` model crate (free, serde, wasm, ts-rs): effort, 8 links, wait, session, attachment, fact kinds, retention class, pure derivations, track protocol v1; its types are the allow list of what may leave a machine.
- Companion `crates/fearlezz-companion` (free): one static binary, faces `hook` (append to local SQLite journal, exit 0, under 10 ms), `mcp` (say status, state a link, open a wait, wait for an answer), `sync` (self starting, one WebSocket to the person's Space, exits after idle). Distributed by Homebrew, nix, release binaries; setup writes global hooks and MCP entries; lowest version from the host.
- Lineage across repositories: MCP `brief(kind)` returns a token the launching agent pastes into the brief; the child's prompt hook finds it locally and sends only the token.
- Proving CLI keeps protocol v2.

## Flows
- Webhook: HMAC check, Queue `hints`, Repo `due(object, now)`, alarm runs `observe(object)` (GET with If-None-Match), one transaction (mirror if newer, seen fact, derive, outbox desired, live patch, fanout to spaces).
- Hook event: local journal, sync batches, Space dedupes by (session, n), opens or closes waits on the person.
- Answer to a wait: page POST with idempotency key and version; Space stores the answer, pushes to that machine's sync; agent receives it in a blocked MCP wait or at its next hook (Stop hook can hold the agent with it).
- Missed webhook: standing `due` per live work (30 s rising to 10 min while not terminal, hourly while the PR is open, daily otherwise), daily installation sweep, cron watchdog for stale Repo heartbeats.
- Outbox: owed = desired hash differs from sent hash; find by external_id before create; backoff 5 s to 1 h with Retry-After; permanent 4xx becomes blocked with its reason shown.

## Cloudflare
DO SQLite: 10 GB per object, alarms retry 6 times (handler always re arms plus watchdog). D1: 10 GB hard cap, so per tenant data must not live in one D1. Queues for hints and fanout with dead letter queues. Workflows only for one off long jobs (moving a repository into its DO). Not fitting: cross tenant queries (export rollups to R2), far readers (inline snapshot), email (outside provider), schema changes across many objects (migrate on wake). Unverified: DO SQLite API from workers-rs 0.9; spike before slice 4, else the DO shell in TypeScript.

## Migration slices
0 PR #122. 1 outbox desired versus sent; one standing (listings read the stored review). 2 observe(work) plus due; webhooks as hints; delete the four cron loops. 3 no GitHub on page load; bounded queries; snapshot inlined. 4 fearlezz-track, Space DO, companion v0 (hooks), board page. 5 waits, inbox, answers back through MCP, told links, brief tokens, effort tree. 6 move each repository into its Repo DO by a Workflow. 7 tiers, compaction, spans, timeline, overview. 8 notifications, plans, billing, organization spaces. Slices 1 to 3 behind a small store seam.

## Risks
Inferred structure wrong (provenance shown, corrections never overridden); copies drift (source versions, rebuild); companion breaks agents (append only, exit 0, fixtures, doctor); privacy (only track types serialize, sessions private until attached, redaction by repository access, a command printing what would be sent); DO hot tenant or cap (small keys, R2 for media, decay, watchdog).

## Needs a decision
- Sessions live in the person's own space, shared only by attaching (costly to undo).
- Titles: sent to the personal space, replaced by the effort title in stubs an organization sees.
- ROADMAP line "MCP layer as a thin layer on the CLI" is superseded by tracking-outside-cli.
- Duplicate migration numbers 0007 and 0014.
