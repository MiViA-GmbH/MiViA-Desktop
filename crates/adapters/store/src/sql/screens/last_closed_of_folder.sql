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
	batch INDEXED BY batch_hist_folder
WHERE
	account_id = ?1
	AND folder_id = ?2
	AND open = 0
	AND deleted_at IS NULL
ORDER BY
	sort_at DESC,
	id DESC
LIMIT
	1
