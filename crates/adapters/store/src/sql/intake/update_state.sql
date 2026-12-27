UPDATE
	source_file
SET
	state = ?2,
	reason = ?3,
	next_attempt_at = CASE
		WHEN ?2 IN ('detected', 'ready', 'unreadable') THEN ?4
		ELSE next_attempt_at
	END
WHERE
	id = ?1
