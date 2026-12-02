-- The GitHub user id of the person a browser session or a CLI token speaks for: a number GitHub
-- never changes, unlike a login, so it names the person's own space (`space.rs`). A row made
-- before this column has none; the host asks GitHub for it the first time the space is needed
-- and keeps it in the row.
ALTER TABLE sessions ADD COLUMN user_id INTEGER;
ALTER TABLE cli_tokens ADD COLUMN user_id INTEGER;
