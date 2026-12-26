SELECT
	batch_id,
	stale,
	replaced_by IS NULL
	AND deleted_at IS NULL,
	(
		SELECT
			count(*)
		FROM
			report_part
		WHERE
			report_id = report.id
	)
FROM
	report
WHERE
	id = ?1
	AND account_id = ?2
