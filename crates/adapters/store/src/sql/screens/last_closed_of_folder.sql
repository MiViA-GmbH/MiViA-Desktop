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
	batch INDEXED BY batch_hist_folder
WHERE
	account_id = ?1
	AND folder_id = ?2
	AND OPEN = 0
	AND deleted_at IS NULL
ORDER BY
	sort_at DESC,
	id DESC
LIMIT
	1
