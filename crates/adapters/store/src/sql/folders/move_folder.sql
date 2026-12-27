UPDATE
	watched_folder
SET
	path = ?3,
	path_key = ?4,
	missing_since = NULL,
	waiting_network_since = NULL
WHERE
	id = ?1
	AND account_id = ?2
