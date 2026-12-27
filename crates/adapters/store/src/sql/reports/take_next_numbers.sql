UPDATE
	report_part
SET
	part_no = - part_no
WHERE
	report_id = ?1
	AND format = ?2
	AND part_no < 0
