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
	batch INDEXED BY batch_attention
WHERE
	account_id = ?1
	AND needs_attention = 1
ORDER BY
	sort_at DESC,
	id DESC
LIMIT
	6
