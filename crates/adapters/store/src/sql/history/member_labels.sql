SELECT
	label
FROM
	source_file INDEXED BY source_file_by_batch
WHERE
	batch_id = ?1
ORDER BY
	arrival_seq
