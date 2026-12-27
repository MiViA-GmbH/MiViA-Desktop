UPDATE
	source_file
SET
	next_attempt_at = ?3,
	attempts = 0
WHERE
	id = ?1
	AND account_id = ?2
	AND state = 'detected'
