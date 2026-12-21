-- What the host tells GitHub as a desired state (`outbox.rs`): one row per record the app keeps
-- on a pull request, its check run and its comment. `desired` is the body the review asks for
-- and `desired_hash` its SHA-256; `sent_hash` is the hash of the body GitHub last confirmed. A
-- row is owed while the two differ, and stays owed until GitHub confirms it. `external` is
-- GitHub's id of the record once the host knows it; before creating one the host looks for one
-- it made already (a check run by its `external_id`, the comment by its marker), so a write
-- whose answer was lost never makes a second. A check run is of one head and one `generation`:
-- a completed check run that goes back to running is a new one. `tries` and `next_at` space out
-- the writes GitHub failed (five seconds doubling to an hour, or its `Retry-After`); a write
-- GitHub refused for good is `blocked` with its reason until the review asks for another body.
CREATE TABLE outbox (
  repo TEXT NOT NULL,
  pull INTEGER NOT NULL,
  kind TEXT NOT NULL,
  work TEXT NOT NULL REFERENCES works (id),
  head TEXT,
  generation INTEGER NOT NULL DEFAULT 0,
  desired TEXT NOT NULL,
  desired_hash TEXT NOT NULL,
  sent_hash TEXT,
  sent_status TEXT,
  external INTEGER,
  tries INTEGER NOT NULL DEFAULT 0,
  next_at REAL NOT NULL DEFAULT 0,
  blocked TEXT,
  -- Whether the app's access refused it (no installation or token, or a `403` or `404` without
  -- a wait): only such a refusal is owed again when the installation changes; a wrong body
  -- stays refused.
  blocked_by_access INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (repo, pull, kind)
);
CREATE INDEX outbox_by_work ON outbox (work);

-- The records the app wrote before, so they are updated, not made again, each with the newest
-- work of its pull request (a renamed branch leaves an older one). Their bodies are not known
-- as desired states yet: the next derive of each review asks for one.
INSERT INTO outbox (repo, pull, kind, work, head, desired, desired_hash, sent_hash, sent_status, external)
SELECT p.repo, p.number, 'check_run', w.id, p.head, '', '', '', json_extract(p.sent, '$.status'), p.check_run
FROM pulls p JOIN works w ON w.id = (
  SELECT id FROM works WHERE repo = p.repo AND pull = p.number ORDER BY rowid DESC LIMIT 1
)
WHERE p.check_run IS NOT NULL;
INSERT INTO outbox (repo, pull, kind, work, desired, desired_hash, sent_hash, external)
SELECT p.repo, p.number, 'comment', w.id, '', '', '', p.comment
FROM pulls p JOIN works w ON w.id = (
  SELECT id FROM works WHERE repo = p.repo AND pull = p.number ORDER BY rowid DESC LIMIT 1
)
WHERE p.comment IS NOT NULL;

ALTER TABLE pulls DROP COLUMN head;
ALTER TABLE pulls DROP COLUMN check_run;
ALTER TABLE pulls DROP COLUMN sent;
ALTER TABLE pulls DROP COLUMN comment;
ALTER TABLE pulls DROP COLUMN comment_body;

-- When a pull request closed, as observing saw it: a closed work is observed daily for a week
-- after, then only when a webhook names it. One closed before is as good as closed long ago.
ALTER TABLE pulls ADD COLUMN closed_at REAL;
UPDATE pulls SET closed_at = 0 WHERE closed != 0;

-- When each work's room next observes it (`reconcile.rs`), reading its pull request, workflow
-- runs, attempts and jobs again from GitHub, and the step its cadence is at: half a minute
-- doubling to ten while its review waits on CI, an hour once it stands while its pull request
-- is open, a day otherwise. A webhook only makes it due now. Null: nothing to watch. Every work
-- is due now once, so the schedule wakes each room and each sets its own alarm.
ALTER TABLE works ADD COLUMN due REAL;
ALTER TABLE works ADD COLUMN due_step REAL;
-- How many hints and run openings made it due: observing reads it before it asks GitHub, and
-- stores its next due time only while it is unchanged, so a hint that came meanwhile is never
-- lost. Clocks of the isolates differ, so a count decides, never a time.
ALTER TABLE works ADD COLUMN hinted INTEGER NOT NULL DEFAULT 0;
UPDATE works SET due = 0;
CREATE INDEX works_due ON works (due) WHERE due IS NOT NULL;

-- The schedule's own loops are gone; their indexes and the day's look at a branch go with them.
DROP INDEX works_unknown_merge;
DROP INDEX attempts_unheard;
ALTER TABLE works DROP COLUMN seen;
