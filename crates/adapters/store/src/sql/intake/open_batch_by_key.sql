SELECT
	id
FROM
	batch
WHERE
	account_id = ?1
	AND batch_key = ?2
	AND OPEN = 1
