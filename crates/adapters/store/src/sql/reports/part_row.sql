SELECT
	report.batch_id AS series,
	part.state AS state,
	part.error AS reason
FROM
	report_part part
	JOIN report ON report.id = part.report_id
WHERE
	part.id = ?1
	AND report.account_id = ?2
	AND report.deleted_at IS NULL
