UPDATE
	report
SET
	attention_cleared_at = ?3
WHERE
	id = ?1
	AND account_id = ?2
	AND stale = 1
	AND deleted_at IS NULL
RETURNING
	batch_id
