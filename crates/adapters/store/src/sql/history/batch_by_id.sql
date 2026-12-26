SELECT
	id,
	label,
	origin,
	folder_id,
	OPEN,
	opened_at,
	closed_at,
	files,
	done,
	failed,
	problems,
	active_count,
	reports_saved,
	reports_problem,
	reports_total,
	reports_stale,
	needs_attention,
	sort_at,
	closure_reason
FROM
	batch
WHERE
	id = ?2
	AND account_id = ?1
	AND deleted_at IS NULL
