SELECT
	id
FROM
	computation
WHERE
	source_file_id = ?1
	AND state IN ('queued', 'submitting', 'computing')
