UPDATE
	computation
SET
	superseded_by = ?1
WHERE
	source_file_id = ?2
	AND model_choice_key = ?3
	AND state = 'superseded'
	AND superseded_by IS NULL
	AND id <> ?1
