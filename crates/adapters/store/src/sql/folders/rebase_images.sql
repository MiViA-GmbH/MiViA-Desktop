UPDATE source_file
SET
	path = ?2 || substr(path, ?3 + 1)
WHERE
	batch_id IN (
		SELECT
			id
		FROM
			batch
		WHERE
			folder_id = ?1
	)
	AND substr(path, 1, ?3) = ?4
