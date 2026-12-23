-- An early yes: a person's looks right on a still of a local run (`fearlezz_proof::early`), kept
-- apart from the verdicts, since a local run is the agent's word. One per picture of a work, the
-- newest. `seen` is exactly what they saw (`early::Seen` as JSON): both files by content and what
-- comparing them found. `user_id` is their GitHub user id, which a login someone else took since
-- does not have.
CREATE TABLE early_yes (
  id TEXT PRIMARY KEY,
  work TEXT NOT NULL REFERENCES works (id),
  check_id TEXT NOT NULL,
  picture TEXT NOT NULL,
  seen TEXT NOT NULL,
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
