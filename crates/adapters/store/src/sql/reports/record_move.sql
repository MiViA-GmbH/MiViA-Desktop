UPDATE
	report_part
SET
	saved_path = COALESCE(saved_path, file_path),
	file_path = ?2,
	moved_to_replaced_at = ?3
WHERE
	id = ?1
