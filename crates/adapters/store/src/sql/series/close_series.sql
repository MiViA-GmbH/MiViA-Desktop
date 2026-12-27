UPDATE
	batch
SET
	open = 0,
	closure_reason = ?2,
	closed_at = ?3,
	sort_at = ?4
WHERE
	id = ?1
