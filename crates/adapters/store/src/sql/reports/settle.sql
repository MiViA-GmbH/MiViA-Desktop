UPDATE
	batch
SET
	needs_attention = 0,
	attention_cleared_at = ?2,
	attention_cleared_how = ?3
WHERE
	id = ?1
	AND needs_attention = 1
	AND problems = 0
	AND reports_problem = 0
	AND (
		?4
		OR reports_stale = 0
	)
