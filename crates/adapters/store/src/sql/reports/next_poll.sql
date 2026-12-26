SELECT
	min(p.next_poll_at)
FROM
	report_part p
	JOIN report r ON r.id = p.report_id
WHERE
	p.state = 'requested'
	AND p.server_report_id IS NOT NULL
	AND p.staging_path IS NULL
	AND r.account_id = ?1
	AND r.deleted_at IS NULL
