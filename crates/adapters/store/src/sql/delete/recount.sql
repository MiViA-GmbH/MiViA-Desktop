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
	done = (
		SELECT
			count(*)
		FROM
			computation
		WHERE
			batch_id = ?1
			AND state = 'done'
	),
	failed = (
		SELECT
			count(*)
		FROM
			computation
		WHERE
			batch_id = ?1
			AND state = 'failed'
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
	active_count = (
		SELECT
			count(*)
		FROM
			computation
		WHERE
			batch_id = ?1
			AND state IN ('queued', 'submitting', 'computing')
	),
	reports_total = (
		SELECT
			count(*)
		FROM
			report_part p
			JOIN report r ON r.id = p.report_id
		WHERE
			r.batch_id = ?1
			AND r.deleted_at IS NULL
	),
	reports_saved = (
		SELECT
			count(*)
		FROM
			report_part p
			JOIN report r ON r.id = p.report_id
		WHERE
			r.batch_id = ?1
			AND r.deleted_at IS NULL
			AND p.state = 'saved'
	),
	reports_problem = (
		SELECT
			count(*)
		FROM
			report_part p
			JOIN report r ON r.id = p.report_id
		WHERE
			r.batch_id = ?1
			AND r.deleted_at IS NULL
			AND p.state IN ('not_saved', 'failed')
	),
	reports_stale = (
		SELECT
			count(*)
		FROM
			report_part p
			JOIN report r ON r.id = p.report_id
		WHERE
			r.batch_id = ?1
			AND r.deleted_at IS NULL
			AND r.stale = 1
			AND r.replaced_by IS NULL
	)
WHERE
	id = ?1
