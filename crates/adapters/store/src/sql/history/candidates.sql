SELECT
	computation.id AS computation,
	computation.batch_id AS series,
	computation.model_choice_key AS choice_key,
	image.label AS label,
	image.arrival_seq AS arrival,
	computation.state AS state,
	computation.reason AS reason,
	image.state = 'rejected' AS file_rejected,
	computation.done_at AS done_at
FROM
	computation INDEXED BY computation_by_batch
	JOIN source_file image ON image.id = computation.source_file_id
WHERE
	computation.batch_id = ?1
	AND computation.account_id = ?2
