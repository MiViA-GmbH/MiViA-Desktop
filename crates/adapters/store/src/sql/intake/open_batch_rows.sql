SELECT
	series.id AS id,
	series.folder_id AS folder,
	series.batch_key AS key,
	series.opened_at AS opened_at,
	ifnull (series.last_member_at, series.opened_at) AS last_member_at,
	series.files AS files,
	(
		SELECT
			count(*)
		FROM
			source_file image
		WHERE
			image.batch_id = series.id
			AND image.state = 'detected'
	) AS detected,
	folder.quiet_period AS quiet_ms
FROM
	batch series INDEXED BY batch_open
	JOIN watched_folder folder ON folder.id = series.folder_id
WHERE
	series.account_id = ?1
	AND series.open = 1
ORDER BY
	series.id
