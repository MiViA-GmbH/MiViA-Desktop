SELECT
	id,
	deleted_at IS NOT NULL AS deleted
FROM
	batch INDEXED BY batch_hist_time
WHERE
	account_id = ?1
ORDER BY
	sort_at,
	id
