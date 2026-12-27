SELECT
	min(next_probe_at)
FROM
	account_hold
WHERE
	account_id = ?1
	AND next_probe_at > ?2
