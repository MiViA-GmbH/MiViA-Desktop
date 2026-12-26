SELECT
	server_job_id
FROM
	computation
WHERE
	id = ?1
	AND account_id = ?2
	AND server_job_id IS NOT NULL
