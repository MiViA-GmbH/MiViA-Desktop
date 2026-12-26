SELECT
	e.id,
	e.at,
	e.tz,
	e.windows_user,
	e.action,
	e.trigger,
	e.before_json,
	e.after_json
FROM
	history_event e INDEXED BY history_event_batch
WHERE
	e.batch_id = ?2
	AND e.id < ?3
	AND e.account_id = ?1
ORDER BY
	e.id DESC
LIMIT
	?4
