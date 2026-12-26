SELECT
	p.id,
	max(p.state)
FROM
	report r INDEXED BY report_by_batch
	JOIN report_part p ON p.report_id = r.id
WHERE
	r.batch_id = ?1
	AND r.replaced_by IS NULL
	AND r.deleted_at IS NULL
	AND p.state IN ('not_saved', 'failed')
