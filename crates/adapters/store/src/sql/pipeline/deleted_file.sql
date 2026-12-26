SELECT
	b.delete_on_server
FROM
	source_file s
	JOIN batch b ON b.id = s.batch_id
WHERE
	s.id = ?1
	AND s.account_id = ?2
	AND s.state = 'vanished'
	AND b.deleted_at IS NOT NULL
