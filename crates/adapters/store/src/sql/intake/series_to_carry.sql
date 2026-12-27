SELECT
	folder_id,
	batch_key,
	label,
	app_version
FROM
	batch
WHERE
	id = ?1
	AND account_id = ?2
