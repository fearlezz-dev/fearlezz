-- Every repository the app is installed on, as GitHub last listed it to the app: its default
-- branch, whose work a page shows apart and whose pictures a showcase shows. The schedule lists
-- the installations again every ten minutes and drops a repository GitHub no longer lists, so a
-- page reads it here and never waits for GitHub.
CREATE TABLE repositories (
  repo TEXT PRIMARY KEY,
  installation INTEGER NOT NULL,
  default_branch TEXT NOT NULL,
  seen INTEGER NOT NULL
);

-- The home page finds the repositories of the most recently active works through it, so a load
-- reads a bounded number of rows however many works the host holds.
CREATE INDEX works_by_active ON works (active);
