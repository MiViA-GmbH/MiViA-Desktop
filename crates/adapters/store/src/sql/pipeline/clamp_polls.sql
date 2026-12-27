UPDATE
	computation
SET
	next_poll_at = ?2
WHERE
	account_id = ?1
	AND state = 'computing'
	AND next_poll_at > ?2
