SELECT
	report.batch_id AS batch,
	report.language AS language,
	EXISTS (
		SELECT
			1
		FROM
			report_part part
		WHERE
			part.report_id = report.replaced_by
	)
	AND NOT EXISTS (
		SELECT
			1
		FROM
			report_part part
		WHERE
			part.report_id = report.replaced_by
			AND part.state <> 'saved'
	) AS replacement_saved,
	EXISTS (
		SELECT
			1
		FROM
			report_part part
		WHERE
			part.report_id = report.id
			AND part.moved_to_replaced_at IS NOT NULL
	) AS moved,
	(
		SELECT
			count(*)
		FROM
			report_part part
		WHERE
			part.report_id = report.id
			AND part.state <> 'saved'
	) AS unsaved
FROM
	report
WHERE
	report.id = ?1
	AND report.account_id = ?2
	AND report.deleted_at IS NULL
