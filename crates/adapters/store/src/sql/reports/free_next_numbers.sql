UPDATE
	report_part
SET
	part_no = - (part_no + 1)
WHERE
	report_id = ?1
	AND format = ?2
	AND part_no > ?3
