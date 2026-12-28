-- Why the merge a person asked for was withdrawn, in plain words, until a person asks again.
ALTER TABLE works ADD COLUMN merge_withdrawn TEXT;

-- Whether what a film's evidence is checked against could not be read when the review was last
-- derived: it is read again within ten minutes, also while GitHub does not answer.
ALTER TABLE works ADD COLUMN unread INTEGER NOT NULL DEFAULT 0;
