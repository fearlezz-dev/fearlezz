-- When the host last heard where an attempt stands (`heard`): from GitHub's `workflow_run`
-- webhook, or from asking GitHub on the schedule. GitHub does not resend a delivery the host
-- missed, so the schedule asks about an attempt not completed that it has not heard of for ten
-- minutes. An attempt kept before this has none, so it is asked about first. One waiting for a
-- person to approve it (`action_required`) is not asked about: a person moves it.
ALTER TABLE attempts ADD COLUMN heard REAL;

-- The attempts the schedule may ask about, least recently heard first.
CREATE INDEX attempts_unheard ON attempts (heard)
  WHERE status NOT IN ('completed', 'action_required');
