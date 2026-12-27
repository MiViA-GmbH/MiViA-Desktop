UPDATE
	computation
SET
	next_attempt_at = ?2
WHERE
	account_id = ?1
	AND state IN ('queued', 'submitting')
	AND next_attempt_at > ?2
