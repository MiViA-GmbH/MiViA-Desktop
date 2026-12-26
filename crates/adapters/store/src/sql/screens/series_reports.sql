SELECT
	report.id AS id,
	report.model_choice_key AS analysis_key,
	report.state AS state,
	report.stale AS stale,
	report.replaced_by AS replaced_by,
	EXISTS (
		SELECT
			1
		FROM
			report_part part
		WHERE
			part.report_id = report.id
			AND part.moved_to_replaced_at IS NOT NULL
	) AS moved
FROM
	report INDEXED BY report_by_batch
WHERE
	report.batch_id = ?2
	AND report.account_id = ?1
	AND report.deleted_at IS NULL
ORDER BY
	report.id
