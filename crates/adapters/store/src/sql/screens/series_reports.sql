SELECT
	r.id,
	r.model_choice_key,
	r.state,
	r.stale,
	r.replaced_by,
	EXISTS (
		SELECT
			1
		FROM
			report_part p
		WHERE
			p.report_id = r.id
			AND p.moved_to_replaced_at IS NOT NULL
	)
FROM
	report r INDEXED BY report_by_batch
WHERE
	r.batch_id = ?2
	AND r.account_id = ?1
	AND r.deleted_at IS NULL
ORDER BY
	r.id
