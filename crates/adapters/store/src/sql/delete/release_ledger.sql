DELETE FROM
	ledger_entry
WHERE
	computation_id IN (
		SELECT
			id
		FROM
			computation
		WHERE
			source_file_id IN (
				SELECT
					value
				FROM
					json_each(?1)
			)
	)
