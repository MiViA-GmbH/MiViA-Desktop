UPDATE
	watched_folder
SET
	removed_at = ?3,
	active = 0
WHERE
	id = ?1
	AND account_id = ?2
