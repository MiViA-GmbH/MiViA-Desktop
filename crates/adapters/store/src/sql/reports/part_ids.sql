SELECT
	p.id
FROM
	report_part p
	JOIN report r ON r.id = p.report_id
WHERE
	p.report_id = ?1
	AND r.account_id = ?2
ORDER BY
	p.format DESC,
	p.part_no
