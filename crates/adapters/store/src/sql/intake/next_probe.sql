SELECT
	min(next_attempt_at)
FROM
	source_file
WHERE
	account_id = ?1
	AND state = 'detected'
