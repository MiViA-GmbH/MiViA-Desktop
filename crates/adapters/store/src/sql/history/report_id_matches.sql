SELECT
	r.batch_id
FROM
	report_part p INDEXED BY report_part_server_id
	JOIN report r ON r.id = p.report_id
WHERE
	p.server_report_id >= ?2
	AND p.server_report_id < ?2 || 'g'
	AND r.account_id = ?1
	AND r.batch_id IS NOT NULL
LIMIT
	20
