-- The last save of what pushes the host took from each page of a person's (`push.rs`): `page` is
-- what the page called itself, `n` which save of its it was, `at` when it came, in milliseconds
-- since the epoch. An earlier one of the same page that ends later changes nothing. Kept for at
-- least a day, far longer than a save is on its way, until the person's next save.
CREATE TABLE choice_turns (
  user_id INTEGER NOT NULL,
  page TEXT NOT NULL,
  n INTEGER NOT NULL,
  at REAL NOT NULL,
  PRIMARY KEY (user_id, page)
);
