SELECT
	report.id AS id,
	report.custom_name AS name,
	report.created_at AS created_at,
	report.state AS state,
	report.stale AS stale,
	report.model_choice_key AS choice_key,
	(
		SELECT
			count(*)
		FROM
			report_member member
		WHERE
			member.report_id = report.id
			AND member.omitted IS NULL
	) AS images,
	(
		SELECT
			computation.batch_id
		FROM
			report_member member
			JOIN computation ON computation.id = member.computation_id
		WHERE
			member.report_id = report.id
		ORDER BY
			member.seq
		LIMIT
			1
	) AS series,
	EXISTS (
		SELECT
			1
		FROM
			report_part part
		WHERE
			part.report_id = report.id
			AND part.state IN ('not_saved', 'failed')
	) AS problem,
	COALESCE(
		(
			SELECT
				part.id
			FROM
				report_part part
			WHERE
				part.report_id = report.id
				AND part.state = 'saved'
				AND part.format = 'pdf'
			ORDER BY
				part.part_no
			LIMIT
				1
		),
		(
			SELECT
				part.id
			FROM
				report_part part
			WHERE
				part.report_id = report.id
				AND part.state = 'saved'
			ORDER BY
				part.part_no
			LIMIT
				1
		)
	) AS saved_part
FROM
	report
WHERE
	report.id = ?1
