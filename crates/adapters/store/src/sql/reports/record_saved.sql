UPDATE
	report_part
SET
	file_path = ?2,
	saved_path = ?2,
	staging_path = NULL,
	save_problem = NULL
WHERE
	id = ?1
