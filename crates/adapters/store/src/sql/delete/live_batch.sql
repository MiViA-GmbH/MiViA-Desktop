SELECT
	OPEN,
	label
FROM
	batch
WHERE
	id = ?1
	AND account_id = ?2
	AND deleted_at IS NULL
