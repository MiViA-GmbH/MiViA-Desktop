SELECT
	id,
	model_choice_key,
	state,
	reason
FROM
	computation
WHERE
	source_file_id = ?1
ORDER BY
	model_choice_key,
	id
