SELECT
	report.id AS id,
	report.created_at AS created_at,
	report.custom_name AS name
FROM
	report INDEXED BY report_custom
WHERE
	report.account_id = ?1
	AND report.kind = 'custom'
	AND report.deleted_at IS NULL
	AND (report.created_at, report.id) < (?2, ?3)
ORDER BY
	report.created_at DESC,
	report.id DESC
LIMIT
	?4
