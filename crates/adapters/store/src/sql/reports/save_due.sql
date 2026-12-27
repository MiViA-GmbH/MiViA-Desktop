SELECT
	p.id
FROM
	report_part p INDEXED BY report_part_save
	JOIN report r ON r.id = p.report_id
WHERE
	p.staging_path IS NOT NULL
	AND p.state IN ('requested', 'not_saved')
	AND p.next_attempt_at <= ?2
	AND r.account_id = ?1
	AND r.deleted_at IS NULL
ORDER BY
	p.next_attempt_at,
	p.id
LIMIT
	10
