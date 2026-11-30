-- When GitHub's `pull_request` webhook last brought a work's head (`head_at`), and what GitHub
-- then said of merging that head into its base, which the schedule asks once the head had no CI
-- run and no workflow attempt for ten minutes: `mergeable` 0 conflicts with `base`, 1 nothing to
-- say (it merges, GitHub names another head, or neither GitHub nor the app knows the pull
-- request), null not known yet. A conflicting pull request runs no `pull_request` workflow, so
-- its review says the conflict instead of waiting for CI. Each new head starts over.
ALTER TABLE works ADD COLUMN head_at REAL;
ALTER TABLE works ADD COLUMN mergeable INTEGER;
ALTER TABLE works ADD COLUMN base TEXT;

-- The heads the schedule may still ask about, newest first.
CREATE INDEX works_unknown_merge ON works (head_at) WHERE mergeable IS NULL;
