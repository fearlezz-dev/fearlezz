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

-- Who made a share, by their GitHub user id: a login can change hands, an id never does.
ALTER TABLE shares ADD COLUMN made_by_id INTEGER;
CREATE INDEX shares_by_maker ON shares (made_by_id);

-- When the sweep last observed each work (`reconcile.rs`), which the repository page's admin
-- section says.
ALTER TABLE works ADD COLUMN observed REAL;
-- The hint count observing read before it asked GitHub: Check again waits until a look began
-- after its own hint, by count, since the isolates' clocks differ.
ALTER TABLE works ADD COLUMN observed_hinted INTEGER;

-- A person's own sign ins, which the settings page lists and ends, by their GitHub user id.
CREATE INDEX sessions_by_user ON sessions (user_id);
CREATE INDEX cli_tokens_by_user ON cli_tokens (user_id);

-- When a CLI signed in, and which Fearlezz it was as its User-Agent named it, so the settings
-- page tells one CLI from another.
ALTER TABLE cli_tokens ADD COLUMN signed_in REAL;
ALTER TABLE cli_tokens ADD COLUMN client TEXT;
