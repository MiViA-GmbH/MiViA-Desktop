UPDATE
	source_file
SET
	next_attempt_at = ?3,
	attempts = ?4,
	first_busy_at = ?5
WHERE
	id = ?1
	AND account_id = ?2
	AND state = 'detected'
