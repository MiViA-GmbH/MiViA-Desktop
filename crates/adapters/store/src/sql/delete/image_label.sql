SELECT
	label
FROM
	source_file
WHERE
	id = ?1
	AND batch_id = ?2
	AND account_id = ?3
