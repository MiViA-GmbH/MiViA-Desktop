SELECT
	computation.id AS id,
	image.server_image_id AS image_id,
	computation.attempts AS attempts
FROM
	computation
	JOIN source_file image ON image.id = computation.source_file_id
WHERE
	computation.submit_attempt_key = ?1
	AND computation.state = 'submitting'
ORDER BY
	computation.id
