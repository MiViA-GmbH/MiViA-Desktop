UPDATE
	batch
SET
	label = ?3,
	label_sort = ?4
WHERE
	id = ?1
	AND account_id = ?2
	AND label_user_set = 0
