SELECT
	label,
	omitted
FROM
	report_member
WHERE
	report_id = ?1
	AND omitted IS NOT NULL
ORDER BY
	seq
