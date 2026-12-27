SELECT
	min(next_attempt_at)
FROM
	computation
WHERE
	state IN ('queued', 'submitting', 'computing')
	AND state = 'queued'
	AND account_id = ?1
	AND next_attempt_at > ?2
