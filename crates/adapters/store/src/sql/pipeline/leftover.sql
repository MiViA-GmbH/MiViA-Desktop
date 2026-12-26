INSERT OR IGNORE INTO
	server_cleanup (account_id, kind, server_id)
SELECT
	?1,
	?2,
	?3
WHERE
	?2 = 'job'
	OR NOT EXISTS (
		SELECT
			1
		FROM
			source_file o
			JOIN batch b ON b.id = o.batch_id
		WHERE
			o.account_id = ?1
			AND o.server_image_id = ?3
			AND b.deleted_at IS NULL
	)
