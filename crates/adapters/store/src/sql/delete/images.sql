SELECT DISTINCT
	s.server_image_id
FROM
	source_file s
WHERE
	s.id IN (
		SELECT
			value
		FROM
			json_each(?1)
	)
	AND s.server_image_id IS NOT NULL
	AND NOT EXISTS (
		SELECT
			1
		FROM
			source_file o
			JOIN batch b ON b.id = o.batch_id
		WHERE
			o.account_id = s.account_id
			AND o.server_image_id = s.server_image_id
			AND b.deleted_at IS NULL
			AND o.id NOT IN (
				SELECT
					value
				FROM
					json_each(?1)
			)
	)
ORDER BY
	s.server_image_id
