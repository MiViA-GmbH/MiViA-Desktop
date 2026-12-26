SELECT
	id,
	server_job_id AS job_id,
	COALESCE(submitted_at, 0) AS submitted_at,
	resubmitted
FROM
	computation
WHERE
	state = 'computing'
	AND account_id = ?1
	AND next_poll_at <= ?2
	AND id NOT IN (
		SELECT
			value
		FROM
			json_each(?3)
	)
ORDER BY
	next_poll_at,
	id
LIMIT
	?4
