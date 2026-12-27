UPDATE
	computation
SET
	server_job_id = ?2,
	result_id = ?3,
	submitted_at = COALESCE(submitted_at, ?4),
	next_poll_at = ?5,
	recovery_due = NULL
WHERE
	id = ?1
