SELECT
	min(part.next_attempt_at)
FROM
	report_part part INDEXED BY report_part_queue
	JOIN report ON report.id = part.report_id
WHERE
	part.state = 'requested'
	AND part.server_report_id IS NULL
	AND part.next_attempt_at > ?2
	AND report.account_id = ?1
	AND report.deleted_at IS NULL
