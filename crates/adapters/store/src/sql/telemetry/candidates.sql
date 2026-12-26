SELECT
	seq,
	session_id,
	account_id,
	recorded_at,
	name,
	category,
	priority = 1 AS interaction,
	payload,
	batch_id,
	sent_at
FROM
	telemetry_event
WHERE
	sent_at IS NULL
	AND batch_id IS NULL
	AND session_id = ?1
	AND account_id IS ?2
ORDER BY
	priority,
	seq
LIMIT
	?3
