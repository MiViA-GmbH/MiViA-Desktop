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
	sent_at >= ?1
ORDER BY
	sent_at DESC,
	priority,
	seq
