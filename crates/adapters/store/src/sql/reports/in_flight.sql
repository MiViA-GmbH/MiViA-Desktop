SELECT
	1
FROM
	report_part INDEXED BY report_part_due
WHERE
	state = 'requested'
	AND server_report_id IS NOT NULL
	AND staging_path IS NULL
LIMIT
	1
