DELETE FROM
	ledger_entry
WHERE
	(folder_id, fingerprint) IN (
		SELECT
			b.folder_id,
			s.fingerprint
		FROM
			source_file s
			JOIN batch b ON b.id = s.batch_id
		WHERE
			s.id = ?1
	)
	AND computation_id IN (
		SELECT
			id
		FROM
			computation
		WHERE
			source_file_id = ?1
			AND state = 'cancelled'
	)
