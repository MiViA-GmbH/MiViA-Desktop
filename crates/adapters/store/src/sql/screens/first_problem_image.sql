SELECT
	f.id,
	f.label,
	CASE
		WHEN f.state IN ('rejected', 'unreadable') THEN f.state
		ELSE (
			SELECT
				c.state
			FROM
				computation c INDEXED BY computation_by_source
			WHERE
				c.source_file_id = f.id
				AND c.state IN ('failed', 'unavailable', 'lost')
			LIMIT
				1
		)
	END
FROM
	source_file f INDEXED BY source_file_by_batch
WHERE
	f.batch_id = ?1
	AND (
		f.state IN ('rejected', 'unreadable')
		OR f.id IN (
			SELECT
				c.source_file_id
			FROM
				computation c INDEXED BY computation_by_batch
			WHERE
				c.batch_id = ?1
				AND c.state IN ('failed', 'unavailable', 'lost')
		)
	)
ORDER BY
	f.arrival_seq
LIMIT
	1
