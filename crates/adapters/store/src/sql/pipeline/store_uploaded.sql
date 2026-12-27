UPDATE
	source_file
SET
	server_image_id = ?2,
	attempts = 0,
	first_busy_at = NULL
WHERE
	id = ?1
