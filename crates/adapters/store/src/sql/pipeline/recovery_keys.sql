SELECT
	submit_attempt_key
FROM
	computation INDEXED BY computation_claim
WHERE
	state IN ('queued', 'submitting', 'computing')
	AND state = 'submitting'
	AND account_id = ?1
	AND recovery_due <= ?2
	AND next_attempt_at <= ?2
	AND submit_attempt_key NOT IN (
		SELECT
			value
		FROM
			json_each(?3)
	)
ORDER BY
	next_attempt_at,
	id
LIMIT
	?4
