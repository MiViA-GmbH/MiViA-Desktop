INSERT INTO
	ledger_entry (
		folder_id,
		fingerprint,
		model_choice_key,
		computation_id
	)
SELECT
	b.folder_id,
	s.fingerprint,
	?2,
	?3
FROM
	source_file s
	JOIN batch b ON b.id = s.batch_id
WHERE
	s.id = ?1
	AND b.folder_id IS NOT NULL
ON CONFLICT
	DO NOTHING
