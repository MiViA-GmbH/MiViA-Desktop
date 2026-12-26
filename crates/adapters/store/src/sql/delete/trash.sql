INSERT INTO
	batch (
		account_id,
		origin,
		batch_key,
		label,
		label_sort,
		open,
		opened_at,
		closed_at,
		sort_at,
		report_settings,
		app_version,
		deleted_at,
		delete_on_server
	)
SELECT
	account_id,
	'one_off',
	'deleted',
	'',
	?4,
	0,
	?2,
	?2,
	?3,
	'{}',
	app_version,
	?2,
	?5
FROM
	batch
WHERE
	id = ?1
RETURNING
	id
