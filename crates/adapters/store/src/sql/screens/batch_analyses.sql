SELECT
	m.model_choice_key,
	m.model_id,
	coalesce(
		(
			SELECT
				k.names
			FROM
				model_catalogue k
			WHERE
				k.account_id = m.account_id
				AND k.model_id = m.model_id
				AND k.customization_id = ifnull(m.customization_id, '')
		),
		m.names
	)
FROM
	batch_model_choice m
WHERE
	m.batch_id = ?1
ORDER BY
	m.model_choice_key
