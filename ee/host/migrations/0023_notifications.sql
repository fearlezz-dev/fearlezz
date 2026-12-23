-- What each work asks of people now and since when, as its room last found it (`notify.rs`):
-- how long the overview says an ask waits. `kind` is an `AskKind`.
CREATE TABLE asks (
  work TEXT NOT NULL REFERENCES works (id),
  kind TEXT NOT NULL,
  since REAL NOT NULL,
  PRIMARY KEY (work, kind)
);

-- The browsers people turned notifications on in, by the start of the SHA-256 of the endpoint
-- their push service takes pushes at: one browser is one person's, whoever turned it on last.
-- `added` is in milliseconds since the epoch.
CREATE TABLE browsers (
  id TEXT PRIMARY KEY,
  user_id INTEGER NOT NULL,
  endpoint TEXT NOT NULL,
  p256dh TEXT NOT NULL,
  auth TEXT NOT NULL,
  name TEXT NOT NULL,
  platform TEXT NOT NULL,
  added REAL NOT NULL
);
CREATE INDEX browsers_by_person ON browsers (user_id, added);

-- The kinds of ask a person turned off: a kind without a row notifies.
CREATE TABLE quiet (
  user_id INTEGER NOT NULL,
  kind TEXT NOT NULL,
  PRIMARY KEY (user_id, kind)
);

-- Whom a work's notification is shown to now and what it asks of them, so each is told once
-- while it waits, and the notification goes once it does not.
CREATE TABLE notified (
  work TEXT NOT NULL REFERENCES works (id),
  user_id INTEGER NOT NULL,
  kind TEXT NOT NULL,
  PRIMARY KEY (work, user_id)
);
