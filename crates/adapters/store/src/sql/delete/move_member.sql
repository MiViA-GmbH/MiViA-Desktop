UPDATE
	source_file
SET
	batch_id = ?2,
	arrival_seq = COALESCE(
		(
			SELECT
				max(arrival_seq)
			FROM
				source_file
			WHERE
				batch_id = ?2
		),
		0
	) + 1
WHERE
	id = ?1
