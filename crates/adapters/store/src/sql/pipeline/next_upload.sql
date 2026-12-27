SELECT
	min(next_attempt_at)
FROM
	source_file
WHERE
	account_id = ?1
	AND state = 'ready'
	AND next_attempt_at > ?2
