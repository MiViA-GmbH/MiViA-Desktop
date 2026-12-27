SELECT
	image.id AS id,
	folder.path AS folder_path,
	image.path AS path,
	image.attempts AS attempts,
	image.first_busy_at AS first_busy_at
FROM
	source_file image
	JOIN batch series ON series.id = image.batch_id
	LEFT JOIN watched_folder folder ON folder.id = series.folder_id
WHERE
	image.account_id = ?1
	AND image.state = 'detected'
	AND image.next_attempt_at <= ?2
	AND image.id NOT IN (
		SELECT
			value
		FROM
			json_each(?3)
	)
ORDER BY
	image.next_attempt_at,
	image.id
LIMIT
	?4
