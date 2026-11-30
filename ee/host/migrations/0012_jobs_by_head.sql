-- The jobs of a repository at one commit (`jobs::jobs_statement`), which every derive of a
-- review reads. Without it D1 walked every job the repository ever had on each check's start
-- and end. `id` comes last so the index also gives the query's order, and SQLite takes it even
-- before ANALYZE has counted the table.
CREATE INDEX jobs_by_head ON jobs (repo, head, id);
