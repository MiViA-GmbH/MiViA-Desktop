DELETE FROM
	ledger_path
WHERE
	folder_id = ?1
	AND fingerprint = ?2
	AND seen_at >= ?3
