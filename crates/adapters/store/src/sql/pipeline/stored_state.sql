SELECT
	batch_id AS series,
	state,
	reason
FROM
	computation
WHERE
	id = ?1
	AND account_id = ?2
