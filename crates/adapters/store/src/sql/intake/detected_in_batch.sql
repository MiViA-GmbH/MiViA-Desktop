SELECT
	id
FROM
	source_file
WHERE
	batch_id = ?1
	AND state = 'detected'
ORDER BY
	arrival_seq
