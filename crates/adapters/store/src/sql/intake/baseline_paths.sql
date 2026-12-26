SELECT
	path
FROM
	ledger_path INDEXED BY ledger_path_by_fingerprint
WHERE
	folder_id = ?1
	AND fingerprint = ?2
	AND seen_at >= ?3
ORDER BY
	path
