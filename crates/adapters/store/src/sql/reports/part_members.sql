SELECT
	m.seq,
	COALESCE(c.server_job_id, o.server_job_id),
	m.label
FROM
	report_member m
	JOIN computation c ON c.id = m.computation_id
	LEFT JOIN computation o ON o.id = c.reused_from
WHERE
	m.report_id = ?1
	AND m.seq > ?2
	AND m.seq <= ?3
	AND m.omitted IS NULL
ORDER BY
	m.seq
