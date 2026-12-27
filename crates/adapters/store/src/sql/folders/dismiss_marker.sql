UPDATE
	watched_folder
SET
	marker_conflict = NULL,
	marker_dismissed = ?3
WHERE
	id = ?1
	AND account_id = ?2
