-- A note on a change: the other pictures of its check that show the same change, which it is on
-- too, as a JSON array of their names. None for a note on one picture.
ALTER TABLE notes ADD COLUMN also TEXT;
