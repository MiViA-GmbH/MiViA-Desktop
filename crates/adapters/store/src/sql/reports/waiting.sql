SELECT
	r.id,
	b.report_settings,
	EXISTS (
		SELECT
			1
		FROM
			source_file s
		WHERE
			s.batch_id = r.batch_id
			AND s.state IN ('detected', 'ready', 'uploading')
	)
	OR EXISTS (
		SELECT
			1
		FROM
			computation c
		WHERE
			c.batch_id = r.batch_id
			AND c.model_choice_key = r.model_choice_key
			AND c.state IN ('queued', 'submitting', 'computing')
	)
FROM
	report r INDEXED BY report_waiting
	JOIN batch b ON b.id = r.batch_id
WHERE
	r.account_id = ?1
	AND r.state = 'waiting'
	AND r.deleted_at IS NULL
ORDER BY
	r.id
