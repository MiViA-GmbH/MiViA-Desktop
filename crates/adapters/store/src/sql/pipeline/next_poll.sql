SELECT
	min(next_poll_at)
FROM
	computation
WHERE
	state = 'computing'
	AND account_id = ?1
