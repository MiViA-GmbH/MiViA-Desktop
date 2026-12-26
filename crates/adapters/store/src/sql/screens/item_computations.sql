SELECT
	source_file_id AS image,
	id,
	model_choice_key,
	state,
	reason
FROM
	computation
WHERE
	source_file_id IN (
		SELECT
			value
		FROM
			json_each(?1)
	)
ORDER BY
	source_file_id,
	model_choice_key,
	id
