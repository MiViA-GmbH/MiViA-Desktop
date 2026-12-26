SELECT
	path,
	size,
	mtime,
	fingerprint = zeroblob(32) AS baseline,
	0 AS given_up
FROM
	ledger_path INDEXED BY ledger_path_by_fingerprint
WHERE
	folder_id = ?1
	AND fingerprint = ?2
