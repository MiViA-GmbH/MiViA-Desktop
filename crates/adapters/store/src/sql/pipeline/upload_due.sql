SELECT
	image.id AS id,
	image.batch_id AS series,
	series.origin = 'one_off' AS one_off,
	series.opened_at AS opened_at,
	image.arrival_seq AS arrival_seq,
	image.path AS path,
	folder.path AS folder_path,
	image.size AS size,
	image.fingerprint AS fingerprint,
	image.attempts AS attempts
FROM
	source_file image
	JOIN batch series ON series.id = image.batch_id
	LEFT JOIN watched_folder folder ON folder.id = series.folder_id
WHERE
	image.account_id = ?1
	AND image.state = 'ready'
	AND image.next_attempt_at <= ?2
	AND image.id NOT IN (
		SELECT
			value
		FROM
			json_each(?3)
	)
	AND image.batch_id NOT IN (
		SELECT
			value
		FROM
			json_each(?5)
	)
	AND EXISTS (
		SELECT
			1
		FROM
			computation
		WHERE
			computation.source_file_id = image.id
			AND computation.state = 'queued'
	)
ORDER BY
	image.next_attempt_at,
	image.id
LIMIT
	?4
