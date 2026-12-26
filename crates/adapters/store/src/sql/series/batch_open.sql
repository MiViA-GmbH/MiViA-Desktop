SELECT
	id
FROM
	batch
WHERE
	account_id = ?1
	AND open = 1
ORDER BY
	id
