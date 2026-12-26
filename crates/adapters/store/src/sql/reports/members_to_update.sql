SELECT
	m.computation_id,
	m.label
FROM
	report_member m
	JOIN computation c ON c.id = m.computation_id
	JOIN batch b ON b.id = c.batch_id
WHERE
	m.report_id = ?1
	AND b.deleted_at IS NULL
ORDER BY
	m.seq
