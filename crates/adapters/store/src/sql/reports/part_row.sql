SELECT
	report.batch_id AS series,
	part.state AS state,
	part.error AS reason,
	report.stale = 1
	AND report.replaced_by IS NULL AS in_stale_report
FROM
	report_part part
	JOIN report ON report.id = part.report_id
WHERE
	part.id = ?1
	AND report.account_id = ?2
	AND report.deleted_at IS NULL
