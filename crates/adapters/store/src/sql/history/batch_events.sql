SELECT
	id,
	at,
	tz,
	windows_user,
	action,
	trigger,
	before_json,
	after_json
FROM
	history_event INDEXED BY history_event_batch
WHERE
	batch_id = ?2
	AND id < ?3
	AND account_id = ?1
ORDER BY
	id DESC
LIMIT
	?4
