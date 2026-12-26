INSERT INTO
	report_part (
		report_id,
		part_no,
		part_count,
		format,
		member_from,
		member_to,
		state,
		split,
		app_version
	)
SELECT
	report_id,
	part_no + 1,
	part_count,
	format,
	?2,
	?3,
	'requested',
	1,
	app_version
FROM
	report_part
WHERE
	id = ?1
