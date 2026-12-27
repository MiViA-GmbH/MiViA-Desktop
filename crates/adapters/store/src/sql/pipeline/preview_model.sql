SELECT
	m.model_id
FROM
	computation c
	JOIN batch_model_choice m ON m.batch_id = c.batch_id
	AND m.model_choice_key = c.model_choice_key
WHERE
	c.id = ?1
	AND c.account_id = ?2
