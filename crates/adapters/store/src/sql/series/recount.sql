UPDATE
	batch
SET
	files = (
		SELECT
			count(*)
		FROM
			source_file
		WHERE
			batch_id = ?1
	),
	problems = (
		SELECT
			count(*)
		FROM
			source_file
		WHERE
			batch_id = ?1
			AND state IN ('rejected', 'unreadable')
	) + (
		SELECT
			count(*)
		FROM
			computation
		WHERE
			batch_id = ?1
			AND state IN ('failed', 'unavailable', 'lost')
	),
	(done, failed, active_count) = (
		SELECT
			count(*) FILTER (
				WHERE
					state = 'done'),
			count(*) FILTER (
				WHERE
					state = 'failed'),
			count(*) FILTER (
				WHERE
					state IN ('queued', 'submitting', 'computing')
			)
		FROM
			computation
		WHERE
			batch_id = ?1
	),
	(
		reports_total,
		reports_saved,
		reports_problem,
		reports_stale
	) = (
		SELECT
			count(*),
			count(*) FILTER (
				WHERE
					part.state = 'saved'),
			count(*) FILTER (
				WHERE
					part.state IN ('not_saved', 'failed')
			),
			count(*) FILTER (
				WHERE
					report.stale = 1
					AND report.replaced_by IS NULL
			)
		FROM
			report
			JOIN report_part part ON part.report_id = report.id
		WHERE
			report.batch_id = ?1
			AND report.deleted_at IS NULL
	)
WHERE
	id = ?1
RETURNING
	problems,
	reports_problem,
	reports_stale
