SELECT
	computation.id AS computation,
	computation.state AS state,
	computation.reason AS reason,
	image.label AS label,
	image.arrival_seq AS arrival,
	image.state = 'rejected' AS rejected
FROM
	computation
	JOIN source_file image ON image.id = computation.source_file_id
WHERE
	computation.batch_id = ?1
	AND computation.model_choice_key = ?2
	AND computation.account_id = ?3
