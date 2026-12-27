SELECT
	p.id AS id,
	p.format AS format,
	p.part_no AS part_no,
	p.part_count AS part_count,
	r.language AS language,
	r.include_images AS include_images,
	r.decimal_separator = ',' AS decimal_comma,
	r.timezone AS timezone,
	p.member_from AS member_from,
	p.member_to AS member_to,
	p.report_id AS report_id,
	p.attempts AS attempts
FROM
	report_part p INDEXED BY report_part_queue
	JOIN report r ON r.id = p.report_id
WHERE
	p.state = 'requested'
	AND p.server_report_id IS NULL
	AND p.next_attempt_at <= ?2
	AND r.account_id = ?1
	AND r.deleted_at IS NULL
ORDER BY
	p.part_no,
	p.report_id,
	p.format DESC
LIMIT
	1
