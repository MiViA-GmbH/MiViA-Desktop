SELECT
	b.id,
	b.label,
	b.origin,
	f.path,
	b.opened_at,
	b.closed_at,
	b.closure_reason
FROM
	batch b
	LEFT JOIN watched_folder f ON f.id = b.folder_id
WHERE
	b.id = ?1
	AND b.account_id = ?2
