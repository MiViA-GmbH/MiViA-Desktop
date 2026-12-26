SELECT
	r.id,
	r.created_at,
	r.custom_name
FROM
	report r INDEXED BY report_custom
WHERE
	r.account_id = ?1
	AND r.kind = 'custom'
	AND r.deleted_at IS NULL
	AND (r.created_at, r.id) < (?2, ?3)
ORDER BY
	r.created_at DESC,
	r.id DESC
LIMIT
	?4
