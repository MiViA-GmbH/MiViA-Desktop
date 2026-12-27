SELECT
	o.server_report_id
FROM
	report r
	JOIN report_part o ON o.report_id = r.replaces
WHERE
	r.id = ?1
	AND o.part_no = 1
	AND o.format = ?2
	AND o.server_report_id IS NOT NULL
