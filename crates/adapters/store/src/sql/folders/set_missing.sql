UPDATE
	watched_folder
SET
	missing_since = ?3,
	waiting_network_since = CASE
		WHEN ?3 IS NULL THEN NULL
		ELSE waiting_network_since
	END
WHERE
	id = ?1
	AND account_id = ?2
