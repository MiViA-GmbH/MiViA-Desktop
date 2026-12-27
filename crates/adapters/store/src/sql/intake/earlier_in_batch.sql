SELECT
	id
FROM
	source_file
WHERE
	batch_id = ?1
	AND fingerprint = ?2
	AND id <> ?3
	AND copy_of IS NULL
	AND state IN (
		'ready',
		'known_content',
		'uploading',
		'uploaded'
	)
ORDER BY
	arrival_seq
LIMIT
	1
