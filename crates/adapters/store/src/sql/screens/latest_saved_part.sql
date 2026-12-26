SELECT
	report.batch_id AS series,
	part.id AS part,
	max(part.format) AS format
FROM
	report INDEXED BY report_by_batch
	JOIN report_part part ON part.report_id = report.id
WHERE
	report.batch_id IN (
		SELECT
			value
		FROM
			json_each(?1)
	)
	AND report.replaced_by IS NULL
	AND report.deleted_at IS NULL
	AND part.state = 'saved'
GROUP BY
	report.batch_id
