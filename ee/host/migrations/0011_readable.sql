-- What GitHub last said of whether a person may read a repository, and when, kept longer than
-- the cache: the home page lists the repositories a person reads from it and asks GitHub again
-- about a few each time, unknown ones first, so it finds new ones without asking about all.
CREATE TABLE readable (
  login TEXT NOT NULL,
  repo TEXT NOT NULL,
  reads INTEGER NOT NULL,
  checked INTEGER NOT NULL,
  PRIMARY KEY (login, repo)
);
