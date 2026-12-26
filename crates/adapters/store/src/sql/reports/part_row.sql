SELECT
	r.batch_id,
	p.state,
	p.error,
	r.stale = 1
	AND r.replaced_by IS NULL
FROM
	report_part p
	JOIN report r ON r.id = p.report_id
WHERE
	p.id = ?1
	AND r.account_id = ?2
	AND r.deleted_at IS NULL
