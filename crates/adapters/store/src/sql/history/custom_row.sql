SELECT
	r.id,
	r.custom_name,
	r.created_at,
	r.state,
	r.stale,
	r.model_choice_key,
	(
		SELECT
			count(*)
		FROM
			report_member rm
		WHERE
			rm.report_id = r.id
			AND rm.omitted IS NULL
	),
	(
		SELECT
			c.batch_id
		FROM
			report_member rm
			JOIN computation c ON c.id = rm.computation_id
		WHERE
			rm.report_id = r.id
		ORDER BY
			rm.seq
		LIMIT
			1
	),
	EXISTS (
		SELECT
			1
		FROM
			report_part p
		WHERE
			p.report_id = r.id
			AND p.state IN ('not_saved', 'failed')
	),
	COALESCE(
		(
			SELECT
				p.id
			FROM
				report_part p
			WHERE
				p.report_id = r.id
				AND p.state = 'saved'
				AND p.format = 'pdf'
			ORDER BY
				p.part_no
			LIMIT
				1
		),
		(
			SELECT
				p.id
			FROM
				report_part p
			WHERE
				p.report_id = r.id
				AND p.state = 'saved'
			ORDER BY
				p.part_no
			LIMIT
				1
		)
	)
FROM
	report r
WHERE
	r.id = ?1
