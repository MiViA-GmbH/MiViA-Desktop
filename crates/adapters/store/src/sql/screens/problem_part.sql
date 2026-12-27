SELECT
	part.id AS id,
	max(part.state) AS state
FROM
	report INDEXED BY report_by_batch
	JOIN report_part part ON part.report_id = report.id
WHERE
	report.batch_id = ?1
	AND report.replaced_by IS NULL
	AND report.deleted_at IS NULL
	AND part.state IN ('not_saved', 'failed')
