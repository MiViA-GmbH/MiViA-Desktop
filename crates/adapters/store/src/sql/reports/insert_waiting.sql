INSERT INTO
	report (
		account_id,
		kind,
		batch_id,
		model_choice_key,
		formats,
		language,
		state,
		created_at,
		app_version
	)
SELECT
	m.account_id,
	'batch',
	m.batch_id,
	m.model_choice_key,
	'',
	'',
	'waiting',
	?2,
	b.app_version
FROM
	batch_model_choice m
	JOIN batch b ON b.id = m.batch_id
WHERE
	m.batch_id = ?1
