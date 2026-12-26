SELECT
	report.batch_id AS series,
	report.id AS report,
	json_object(
		'part',
		part.part_no,
		'parts',
		part.part_count,
		'format',
		part.format,
		'sha256',
		lower(hex(part.sha256)),
		'size',
		part.size,
		'appVersion',
		part.app_version,
		'serverVersion',
		part.server_version,
		'serverReportId',
		part.server_report_id
	) AS details
FROM
	report_part part
	JOIN report ON report.id = part.report_id
WHERE
	part.id = ?1
