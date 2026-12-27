UPDATE
	source_file
SET
	next_attempt_at = ?2
WHERE
	account_id = ?1
	AND state IN ('detected', 'ready')
	AND next_attempt_at > ?2
