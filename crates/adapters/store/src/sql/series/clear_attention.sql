UPDATE
	batch
SET
	needs_attention = 0,
	attention_cleared_at = ?3,
	attention_cleared_how = ?4
WHERE
	id = ?1
	AND account_id = ?2
	AND needs_attention = 1
