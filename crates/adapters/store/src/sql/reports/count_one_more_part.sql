UPDATE
	report_part
SET
	part_count = part_count + 1
WHERE
	report_id = ?1
	AND format = ?2
