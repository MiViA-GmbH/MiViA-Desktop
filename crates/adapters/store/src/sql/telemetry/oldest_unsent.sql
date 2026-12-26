SELECT
	session_id,
	account_id
FROM
	telemetry_event
WHERE
	sent_at IS NULL
	AND batch_id IS NULL
ORDER BY
	seq
LIMIT
	1
