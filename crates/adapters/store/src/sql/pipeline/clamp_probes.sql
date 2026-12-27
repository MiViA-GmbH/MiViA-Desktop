UPDATE
	account_hold
SET
	next_probe_at = ?2
WHERE
	account_id = ?1
	AND next_probe_at > ?2
