-- An early yes: a person's looks right on a still of a local run (`fearlezz_proof::early`), kept
-- apart from the verdicts, since a local run is the agent's word. One per picture of a work, the
-- newest. `seen` is exactly what they saw (`early::Seen` as JSON): both files by content and what
-- comparing them found. `looked` names the picture of the same check they looked at in this one's
-- place, when one look answered for both: the yes then leans on theirs on that one. `user_id` is their GitHub user id, which a login someone else took since
-- does not have.
CREATE TABLE early_yes (
  id TEXT PRIMARY KEY,
  work TEXT NOT NULL REFERENCES works (id),
  check_id TEXT NOT NULL,
  picture TEXT NOT NULL,
  seen TEXT NOT NULL,
  looked TEXT,
  user_id INTEGER NOT NULL,
  login TEXT NOT NULL,
  at REAL NOT NULL,
  run TEXT NOT NULL REFERENCES runs (id),
  head TEXT NOT NULL,
  UNIQUE (work, check_id, picture)
);

-- The CI runs an early yes counts for: as the run ended it had taken exactly what the person
-- saw, and GitHub said they may write the repository. A yes given again is another row with
-- another id, so nothing counted for the one before it.
CREATE TABLE early_counted (
  early TEXT NOT NULL,
  run TEXT NOT NULL,
  PRIMARY KEY (early, run)
);

-- Whether a local run changed or took away something of a check it had already shown: a person may
-- have looked at what it showed first, so no early yes is taken on it.
-- The local runs from before this was kept may have done so unseen.
ALTER TABLE runs ADD COLUMN redrawn INTEGER NOT NULL DEFAULT 0;
UPDATE runs SET redrawn = 1 WHERE json_extract(source, '$.kind') = 'local';
