SELECT
	count(*)
FROM
	computation
WHERE
	state = 'computing'
	AND account_id = ?1
