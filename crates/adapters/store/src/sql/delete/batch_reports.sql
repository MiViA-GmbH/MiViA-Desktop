SELECT
	id
FROM
	report
WHERE
	batch_id = ?1
	AND deleted_at IS NULL
ORDER BY
	id
