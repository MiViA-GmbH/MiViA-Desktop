SELECT
	model_id,
	customization_id
FROM
	folder_model_choice
WHERE
	folder_id = ?1
ORDER BY
	position
