SELECT
	image.id AS id,
	image.batch_id AS series,
	image.path AS path,
	image.state AS state,
	image.reason AS reason,
	image.size AS size,
	image.mtime AS mtime
FROM
	batch series INDEXED BY batch_open
	JOIN source_file image ON image.batch_id = series.id
WHERE
	series.account_id = ?1
	AND series.open = 1
	AND series.folder_id = ?2
	AND image.state NOT IN ('vanished', 'unreadable')
UNION ALL
SELECT
	image.id AS id,
	image.batch_id AS series,
	image.path AS path,
	image.state AS state,
	image.reason AS reason,
	image.size AS size,
	image.mtime AS mtime
FROM
	source_file image INDEXED BY source_file_due
	JOIN batch series ON series.id = image.batch_id
WHERE
	image.account_id = ?1
	AND image.state = 'detected'
	AND series.open = 0
	AND series.folder_id = ?2
