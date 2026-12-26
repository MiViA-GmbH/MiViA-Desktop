SELECT
	id,
	part_no,
	part_count,
	format,
	member_from,
	member_to,
	state,
	coalesce(save_problem, error) AS reason,
	file_path
FROM
	report_part
WHERE
	report_id = ?1
ORDER BY
	part_no,
	format
