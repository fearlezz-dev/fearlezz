-- Where each person's agent sessions work, by repository (lowercased) and branch, as their
-- companion's signals name it: whose space a work's asks go to (`asks.rs`). `login` is the
-- person's login when they last said so, which GitHub's collaborators name; `last` when a
-- session last named the place, in milliseconds since the epoch.
CREATE TABLE places (
  user_id INTEGER NOT NULL,
  repo TEXT NOT NULL,
  branch TEXT NOT NULL,
  login TEXT NOT NULL,
  last REAL NOT NULL,
  PRIMARY KEY (user_id, repo, branch)
);
CREATE INDEX places_by_branch ON places (repo, branch, last);

-- What a work last asked of each person's space, as the space took it: the asks as sent, so a
-- work that asks the same again sends nothing, and a person it no longer asks is told so once.
CREATE TABLE asked (
  work TEXT NOT NULL REFERENCES works (id),
  user_id INTEGER NOT NULL,
  sent TEXT,
  PRIMARY KEY (work, user_id)
);
