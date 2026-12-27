INSERT INTO
	report_part (
		report_id,
		part_no,
		part_count,
		format,
		member_from,
		member_to,
		state,
		app_version
	)
SELECT
	?1,
	?2,
	?3,
	?4,
	?5,
	?6,
	'requested',
	app_version
FROM
	report
WHERE
	id = ?1
