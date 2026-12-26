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
	?1,
	'batch',
	b.id,
	?3,
	?4,
	?5,
	'creating',
	?6,
	?7
FROM
	batch b
WHERE
	b.id = ?2
	AND b.account_id = ?1
RETURNING
	id
