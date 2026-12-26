SELECT
	report.id AS id,
	series.report_settings AS settings_json,
	EXISTS (
		SELECT
			1
		FROM
			source_file image
		WHERE
			image.batch_id = report.batch_id
			AND image.state IN ('detected', 'ready', 'uploading')
	)
	OR EXISTS (
		SELECT
			1
		FROM
			computation
		WHERE
			computation.batch_id = report.batch_id
			AND computation.model_choice_key = report.model_choice_key
			AND computation.state IN ('queued', 'submitting', 'computing')
	) AS pending
FROM
	report INDEXED BY report_waiting
	JOIN batch series ON series.id = report.batch_id
WHERE
	report.account_id = ?1
	AND report.state = 'waiting'
	AND report.deleted_at IS NULL
ORDER BY
	report.id
