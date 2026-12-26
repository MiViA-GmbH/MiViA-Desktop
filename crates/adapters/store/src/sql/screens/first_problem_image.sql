SELECT
	CAST(image.id AS TEXT) AS "itemId",
	image.label AS name,
	CASE
		WHEN image.state IN ('rejected', 'unreadable') THEN image.state
		ELSE (
			SELECT
				computation.state
			FROM
				computation INDEXED BY computation_by_source
			WHERE
				computation.source_file_id = image.id
				AND computation.state IN ('failed', 'unavailable', 'lost')
			LIMIT
				1
		)
	END AS state
FROM
	source_file image INDEXED BY source_file_by_batch
WHERE
	image.batch_id = ?1
	AND (
		image.state IN ('rejected', 'unreadable')
		OR image.id IN (
			SELECT
				computation.source_file_id
			FROM
				computation INDEXED BY computation_by_batch
			WHERE
				computation.batch_id = ?1
				AND computation.state IN ('failed', 'unavailable', 'lost')
		)
	)
ORDER BY
	image.arrival_seq
LIMIT
	1
