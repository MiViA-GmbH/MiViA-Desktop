SELECT
	id
FROM
	source_file
WHERE
	account_id = ?1
	AND state = 'uploading'
