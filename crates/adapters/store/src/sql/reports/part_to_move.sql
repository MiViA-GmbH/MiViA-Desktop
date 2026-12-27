SELECT
	report.batch_id AS series,
	report.id AS report,
	part.file_path AS path
FROM
	report_part part
	JOIN report ON report.id = part.report_id
WHERE
	part.id = ?1
	AND report.account_id = ?2
	AND report.deleted_at IS NULL
