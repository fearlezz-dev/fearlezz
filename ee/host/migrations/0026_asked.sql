-- What a pull request's description says was asked (`fearlezz_proof::asked::Asked` as JSON), none
-- when it says nothing, as GitHub said it when its work was last observed. By pull request, so
-- another one opened from the same branch never takes it over.
ALTER TABLE pulls ADD COLUMN asked TEXT;

-- The same with where each part stands on the work's head (`asked::Shown` as JSON), as pages last
-- got it: derived again with the review and written with it, never read as proof. `null` in it
-- once another pull request took the work over, so the next derivation tells open pages.
ALTER TABLE works ADD COLUMN asked_shown TEXT;

-- The works of open pull requests are due once, so what their descriptions say is known soon.
UPDATE works SET due = 0, hinted = hinted + 1
WHERE pull IS NOT NULL AND gone IS NULL
AND NOT COALESCE((SELECT closed FROM pulls p WHERE p.repo = works.repo AND p.number = works.pull), 0);
