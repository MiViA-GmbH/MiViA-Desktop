UPDATE
	source_file
SET
	fingerprint = ?2,
	size = ?3,
	mtime = ?4,
	change_time = ?5,
	attempts = 0,
	first_busy_at = NULL
WHERE
	id = ?1
