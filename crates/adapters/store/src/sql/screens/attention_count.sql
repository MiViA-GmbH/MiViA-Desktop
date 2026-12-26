SELECT
	count(*)
FROM
	batch INDEXED BY batch_attention
WHERE
	account_id = ?1
	AND needs_attention = 1
