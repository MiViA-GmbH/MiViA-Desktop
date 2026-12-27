SELECT
	image.path AS path,
	image.size AS size,
	image.next_attempt_at AS mtime,
	0 AS baseline,
	1 AS given_up
FROM
	source_file image INDEXED BY source_file_due
	JOIN batch series ON series.id = image.batch_id
WHERE
	image.account_id = ?2
	AND image.state = 'unreadable'
	AND series.folder_id = ?1
UNION ALL
SELECT
	path,
	size,
	mtime,
	fingerprint = zeroblob(32),
	0
FROM
	ledger_path
WHERE
	folder_id = ?1
