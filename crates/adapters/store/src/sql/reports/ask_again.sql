UPDATE
	report_part
SET
	next_attempt_at = 0,
	rerequests = ?2,
	server_report_id = CASE
		WHEN staging_path IS NULL THEN NULL
		ELSE server_report_id
	END
WHERE
	id = ?1
