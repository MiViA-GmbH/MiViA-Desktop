UPDATE
	computation
SET
	recovery_due = ?2
WHERE
	account_id = ?1
	AND state = 'submitting'
