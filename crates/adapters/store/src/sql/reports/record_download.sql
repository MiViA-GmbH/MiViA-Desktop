UPDATE
	report_part
SET
	staging_path = ?2,
	size = ?3,
	sha256 = ?4,
	next_attempt_at = 0
WHERE
	id = ?1
