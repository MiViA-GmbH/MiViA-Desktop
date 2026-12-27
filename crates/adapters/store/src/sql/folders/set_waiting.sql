UPDATE
	watched_folder
SET
	waiting_network_since = ?3,
	missing_since = NULL
WHERE
	id = ?1
	AND account_id = ?2
