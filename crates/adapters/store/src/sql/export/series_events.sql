SELECT
	e.id,
	e.at,
	e.tz,
	e.windows_user,
	e.batch_id,
	e.computation_id,
	e.report_id,
	e.action,
	e.trigger,
	e.before_json,
	e.after_json
FROM
	history_event e INDEXED BY history_event_batch
WHERE
	e.batch_id = ?1
ORDER BY
	e.id
