UPDATE
	report_part
SET
	state = ?2,
	error = ?3,
	saved_at = CASE
		WHEN ?2 = 'saved' THEN ?4
		ELSE saved_at
	END
WHERE
	id = ?1
