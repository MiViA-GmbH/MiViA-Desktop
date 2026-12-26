SELECT
	id
FROM
	batch
WHERE
	account_id = ?1
	AND OPEN = 1
ORDER BY
	id
