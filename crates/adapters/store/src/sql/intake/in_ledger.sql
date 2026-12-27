SELECT
	1
FROM
	ledger_entry
WHERE
	folder_id = ?1
	AND fingerprint = ?2
LIMIT
	1
