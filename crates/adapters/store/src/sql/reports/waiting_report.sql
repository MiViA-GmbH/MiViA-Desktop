SELECT
	batch_id AS series,
	model_choice_key AS choice_key
FROM
	report
WHERE
	id = ?1
	AND account_id = ?2
	AND state = 'waiting'
