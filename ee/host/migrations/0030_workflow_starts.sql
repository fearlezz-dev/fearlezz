-- The pull requests whose workflows GitHub holds until someone who may write starts them, as the
-- schedule last read them (`starts.rs`), each with the commit they are held at.
CREATE TABLE starts (
  repo TEXT NOT NULL,
  pull INTEGER NOT NULL,
  repository TEXT NOT NULL,
  head TEXT NOT NULL,
  title TEXT NOT NULL,
  url TEXT NOT NULL,
  since REAL NOT NULL,
  PRIMARY KEY (repo, pull)
);

-- When each repository's are read next (`due`), when GitHub was last asked for them, whatever came
-- of it (`tried`), when it last gave an answer that was kept (`read`), how many webhooks moved
-- them (`hinted`): what a read found is kept only while the count is the one it began with, and
-- whether a webhook said GitHub holds a run there since the last answer that was kept (`held`).
CREATE TABLE start_reads (
  repo TEXT PRIMARY KEY,
  due REAL NOT NULL,
  hinted INTEGER NOT NULL DEFAULT 0,
  held INTEGER NOT NULL DEFAULT 0,
  tried REAL,
  read REAL
);
