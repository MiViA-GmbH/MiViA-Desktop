SELECT
	id,
	model_choice_key
FROM
	computation
WHERE
	state IN ('queued', 'submitting', 'computing')
	AND state = 'queued'
	AND account_id = ?1
