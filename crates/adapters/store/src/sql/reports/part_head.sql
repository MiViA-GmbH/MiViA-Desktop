SELECT
	p.report_id,
	p.format,
	p.part_no,
	p.member_from,
	p.member_to,
	p.split,
	p.rerequests
FROM
	report_part p
	JOIN report r ON r.id = p.report_id
WHERE
	p.id = ?1
	AND r.account_id = ?2
	AND r.deleted_at IS NULL
