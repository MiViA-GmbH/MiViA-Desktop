SELECT
	min(max(recovery_due, next_attempt_at))
FROM
	computation INDEXED BY computation_claim
WHERE
	state IN ('queued', 'submitting', 'computing')
	AND state = 'submitting'
	AND account_id = ?1
	AND max(recovery_due, next_attempt_at) > ?2
