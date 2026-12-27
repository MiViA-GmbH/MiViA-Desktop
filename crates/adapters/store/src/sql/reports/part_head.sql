SELECT
	part.report_id AS report,
	part.format AS format,
	part.part_no AS number,
	part.member_from AS member_from,
	part.member_to AS member_to,
	part.split AS split,
	part.rerequests AS rerequests
FROM
	report_part part
	JOIN report ON report.id = part.report_id
WHERE
	part.id = ?1
	AND report.account_id = ?2
	AND report.deleted_at IS NULL
