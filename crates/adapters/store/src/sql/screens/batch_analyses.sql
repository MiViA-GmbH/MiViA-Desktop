SELECT
	choice.batch_id AS series,
	choice.model_choice_key AS key,
	choice.model_id AS model_id,
	coalesce(
		(
			SELECT
				model.names
			FROM
				model_catalogue model
			WHERE
				model.account_id = choice.account_id
				AND model.model_id = choice.model_id
				AND model.customization_id = ifnull (choice.customization_id, '')
		),
		choice.names
	) AS names
FROM
	batch_model_choice choice
WHERE
	choice.batch_id IN (
		SELECT
			value
		FROM
			json_each(?1)
	)
ORDER BY
	choice.batch_id,
	choice.model_choice_key
