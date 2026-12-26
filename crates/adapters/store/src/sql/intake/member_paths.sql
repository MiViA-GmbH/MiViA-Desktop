SELECT
	path
FROM
	source_file
WHERE
	batch_id = ?1
	AND account_id = ?2
	AND state NOT IN ('vanished', 'unreadable', 'known_file')
ORDER BY
	arrival_seq
