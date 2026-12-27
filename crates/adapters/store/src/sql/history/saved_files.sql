SELECT
	p.file_path
FROM
	report r INDEXED BY report_by_batch
	JOIN report_part p ON p.report_id = r.id
WHERE
	r.batch_id = ?1
	AND p.state = 'saved'
	AND p.file_path IS NOT NULL
