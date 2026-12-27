SELECT
	b.open = 1
	OR NOT EXISTS (
		SELECT
			1
		FROM
			report r INDEXED BY report_by_batch
			JOIN report_part p ON p.report_id = r.id
		WHERE
			r.batch_id = b.id
			AND (
				p.requested_at IS NOT NULL
				OR p.server_report_id IS NOT NULL
			)
	)
FROM
	batch b
WHERE
	b.id = ?1
