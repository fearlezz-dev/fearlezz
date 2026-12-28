-- What a person said of a picture after an ask of theirs that was still under way: a page that is
-- left sends what waits without an answer to that ask, which may then arrive last. `ask` is the
-- id the page gave it; when it arrives it says nothing of these pictures. Kept for a day.
CREATE TABLE overtaken (
  work TEXT NOT NULL REFERENCES works (id),
  login TEXT NOT NULL,
  ask TEXT NOT NULL,
  check_id TEXT NOT NULL,
  picture TEXT NOT NULL,
  at REAL NOT NULL,
  PRIMARY KEY (work, login, ask, check_id, picture)
);
CREATE INDEX overtaken_at ON overtaken (at);
