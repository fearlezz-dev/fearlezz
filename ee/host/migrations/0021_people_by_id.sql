-- Shares and CLI sign ins kept before they named the person's GitHub user id learn it from a
-- sign in of the same login that knows it. Run once, before any login could change hands
-- under the host. A row nothing knows the id of stays without one, so no settings page lists it.
UPDATE shares SET made_by_id = (
  SELECT user_id FROM sessions WHERE sessions.login = shares.made_by COLLATE NOCASE AND user_id IS NOT NULL
  UNION ALL
  SELECT user_id FROM cli_tokens WHERE cli_tokens.login = shares.made_by COLLATE NOCASE AND user_id IS NOT NULL
  LIMIT 1
) WHERE made_by_id IS NULL;

UPDATE cli_tokens SET user_id = (
  SELECT user_id FROM sessions WHERE sessions.login = cli_tokens.login COLLATE NOCASE AND user_id IS NOT NULL
  UNION ALL
  SELECT t.user_id FROM cli_tokens t WHERE t.login = cli_tokens.login COLLATE NOCASE AND t.user_id IS NOT NULL
  LIMIT 1
) WHERE user_id IS NULL;
