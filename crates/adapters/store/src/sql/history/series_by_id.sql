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
	batch NOT INDEXED
WHERE
	account_id = ?1
	AND id IN (
		SELECT
			value
		FROM
			json_each(?2)
	)
	AND deleted_at IS NULL
