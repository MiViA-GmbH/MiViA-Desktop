INSERT INTO
	source_file (
		account_id,
		batch_id,
		path,
		label,
		size,
		mtime,
		state,
		arrival_seq,
		next_attempt_at
	)
SELECT
	?1,
	b.id,
	?3,
	?4,
	?5,
	?6,
	'detected',
	COALESCE(
		(
			SELECT
				max(arrival_seq)
			FROM
				source_file
			WHERE
				batch_id = b.id
		),
		0
	) + 1,
	?7
FROM
	batch b
WHERE
	b.id = ?2
	AND b.account_id = ?1
RETURNING
	id
