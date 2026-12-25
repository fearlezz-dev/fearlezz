-- Whether a work's pull request is a draft, as GitHub said when the work was last observed: GitHub
-- merges none, so nobody is asked to merge it until it is ready for review.
ALTER TABLE works ADD COLUMN draft INTEGER NOT NULL DEFAULT 0;

-- The works of open pull requests are due once, so the drafts among them are known within minutes.
UPDATE works SET due = 0, hinted = hinted + 1
WHERE pull IS NOT NULL AND gone IS NULL
AND NOT COALESCE((SELECT closed FROM pulls p WHERE p.repo = works.repo AND p.number = works.pull), 0);
