SELECT
	computation.superseded_by AS superseded_by,
	computation.state AS state,
	computation.reason AS reason,
	image.state = 'rejected' AS rejected
FROM
	computation
	JOIN source_file image ON image.id = computation.source_file_id
WHERE
	computation.id = ?1
