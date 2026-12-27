SELECT
	id
FROM
	source_file
WHERE
	batch_id = ?1
ORDER BY
	arrival_seq
