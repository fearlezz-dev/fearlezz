-- A run's files move off a row each: D1 bills every row written and every index row of it, and
-- a run of pictures named hundreds of files, most of them the same bytes as the run before.
-- A check's files are now one JSON object on its row (`{"<path>": {"sha256", "size"}}`),
-- written with its entry, and the files the run's done named are one on the run's row. A run's
-- files are both, the run's winning at a path.
ALTER TABLE checks ADD COLUMN files TEXT;
ALTER TABLE runs ADD COLUMN files TEXT;

-- A blob a run named but the repository does not hold yet is a row too, with `held` 0 until its
-- bytes come: what lets those bytes be uploaded, at the size the run named. Every row that
-- is there now is held.
ALTER TABLE blobs ADD COLUMN size INTEGER;
ALTER TABLE blobs ADD COLUMN held INTEGER NOT NULL DEFAULT 1;

UPDATE runs SET files = (
  SELECT json_group_object(path, json_object('sha256', sha256, 'size', size))
  FROM files WHERE run = runs.id
) WHERE EXISTS (SELECT 1 FROM files WHERE run = runs.id);

UPDATE blobs SET size = (SELECT size FROM files WHERE sha256 = blobs.sha256 LIMIT 1);

INSERT INTO blobs (repo, sha256, size, held)
SELECT w.repo, f.sha256, MAX(f.size), 0
FROM files f JOIN runs r ON r.id = f.run JOIN works w ON w.id = r.work
WHERE NOT EXISTS (SELECT 1 FROM blobs b WHERE b.repo = w.repo AND b.sha256 = f.sha256)
GROUP BY w.repo, f.sha256;

-- `files` stays until the worker that reads it is gone: the deploy applies this a few seconds
-- before the new worker serves, and the old one's every step, upload and done needs it, and a
-- CLI that hears one error sends nothing more of its run. A later migration drops it.
