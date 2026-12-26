SELECT
	b.id,
	b.folder_id,
	b.batch_key,
	b.opened_at,
	ifnull(b.last_member_at, b.opened_at),
	b.files,
	(
		SELECT
			count(*)
		FROM
			source_file s
		WHERE
			s.batch_id = b.id
			AND s.state = 'detected'
	),
	f.quiet_period
FROM
	batch b INDEXED BY batch_open
	JOIN watched_folder f ON f.id = b.folder_id
WHERE
	b.account_id = ?1
	AND b.open = 1
ORDER BY
	b.id
