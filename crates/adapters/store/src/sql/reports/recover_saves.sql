UPDATE
	report_part
SET
	next_attempt_at = ?2
WHERE
	staging_path IS NOT NULL
	AND state IN ('requested', 'not_saved')
	AND next_attempt_at > ?2
	AND report_id IN (
		SELECT
			id
		FROM
			report
		WHERE
			account_id = ?1
	)
