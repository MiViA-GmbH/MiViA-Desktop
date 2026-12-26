SELECT
	p.id AS id,
	p.server_report_id AS server_id,
	p.format AS format,
	COALESCE(p.requested_at, 0) AS requested_at,
	p.rerequests AS rerequests,
	p.split AS split
FROM
	report_part p
	JOIN report r ON r.id = p.report_id
WHERE
	p.state = 'requested'
	AND p.server_report_id IS NOT NULL
	AND p.staging_path IS NULL
	AND p.next_poll_at <= ?2
	AND r.account_id = ?1
	AND r.deleted_at IS NULL
ORDER BY
	p.next_poll_at,
	p.id
LIMIT
	10
