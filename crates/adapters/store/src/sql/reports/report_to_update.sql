SELECT
	batch_id,
	formats,
	stale,
	replaced_by
FROM
	report
WHERE
	id = ?1
	AND account_id = ?2
	AND deleted_at IS NULL
