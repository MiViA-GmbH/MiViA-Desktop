SELECT
	r.batch_id,
	r.id,
	json_object(
		'part',
		p.part_no,
		'parts',
		p.part_count,
		'format',
		p.format,
		'sha256',
		lower(hex(p.sha256)),
		'size',
		p.size,
		'appVersion',
		p.app_version,
		'serverVersion',
		p.server_version,
		'serverReportId',
		p.server_report_id
	)
FROM
	report_part p
	JOIN report r ON r.id = p.report_id
WHERE
	p.id = ?1
