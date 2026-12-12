-- How each job ended, so a review that says cancelled while every job passed shows as stuck
-- (`fearlezz_proof::review::Stuck`).
ALTER TABLE jobs ADD COLUMN conclusion TEXT;

-- What the outbox last tried and what GitHub answered when it failed, so the repository page
-- says what is owed and why (`outbox.rs`).
ALTER TABLE outbox ADD COLUMN tried_at REAL;
ALTER TABLE outbox ADD COLUMN last_error TEXT;

-- How often a share link was opened, and when last, for the settings page of the person who
-- made it.
ALTER TABLE shares ADD COLUMN opened INTEGER NOT NULL DEFAULT 0;
ALTER TABLE shares ADD COLUMN opened_at REAL;

CREATE INDEX shares_by_maker ON shares (made_by COLLATE NOCASE);

-- When the sweep last observed each work (`reconcile.rs`), which the repository page's admin
-- section says.
ALTER TABLE works ADD COLUMN observed REAL;
-- The hint count observing read before it asked GitHub: Check again waits until a look began
-- after its own hint, by count, since the isolates' clocks differ.
ALTER TABLE works ADD COLUMN observed_hinted INTEGER;

-- A person's own sign ins, which the settings page lists and ends: by their GitHub user id, or
-- by login for a row kept before user ids were.
CREATE INDEX sessions_by_user ON sessions (user_id);
CREATE INDEX sessions_by_login ON sessions (login COLLATE NOCASE);
CREATE INDEX cli_tokens_by_user ON cli_tokens (user_id);
CREATE INDEX cli_tokens_by_login ON cli_tokens (login COLLATE NOCASE);
