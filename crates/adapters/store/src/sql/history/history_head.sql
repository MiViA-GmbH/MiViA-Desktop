SELECT
	id,
	label,
	folder_id,
	open,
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
	closure_reason
FROM
	batch INDEXED BY batch_open
WHERE
	account_id = ?1
	AND open = 1
ORDER BY
	id DESC
