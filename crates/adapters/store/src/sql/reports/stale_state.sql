SELECT
	batch_id AS series,
	stale,
	replaced_by IS NULL
	AND deleted_at IS NULL AS counts,
	(
		SELECT
			count(*)
		FROM
			report_part
		WHERE
			report_id = report.id
	) AS parts
FROM
	report
WHERE
	id = ?1
	AND account_id = ?2
