UPDATE
	report_part
SET
	next_poll_at = ?2
WHERE
	state = 'requested'
	AND server_report_id IS NOT NULL
	AND staging_path IS NULL
	AND next_poll_at > ?2
	AND report_id IN (
		SELECT
			id
		FROM
			report
		WHERE
			account_id = ?1
	)
