-- Who opened a work's pull request, as GitHub's `pull_request` webhook names them, so the home
-- page lists a person's own pull requests. None for a branch without one, or a pull request the
-- webhook has not told of since.
ALTER TABLE works ADD COLUMN author TEXT;
