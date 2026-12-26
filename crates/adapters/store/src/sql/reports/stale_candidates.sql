SELECT DISTINCT
	m.report_id
FROM
	report_member m
	JOIN report r ON r.id = m.report_id
WHERE
	m.computation_id = ?1
	AND r.stale = 0
	AND r.deleted_at IS NULL
	AND EXISTS (
		SELECT
			1
		FROM
			report_part p
		WHERE
			p.report_id = r.id
			AND p.state = 'saved'
	)
