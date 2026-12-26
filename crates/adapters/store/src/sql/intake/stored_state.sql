SELECT
	batch_id AS series,
	state,
	reason
FROM
	source_file
WHERE
	id = ?1
	AND account_id = ?2
