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
	AND batch_id = (
		SELECT
			batch_id
		FROM
			telemetry_event
		WHERE
			sent_at IS NULL
			AND batch_id IS NOT NULL
		ORDER BY
			seq
		LIMIT
			1
	)
ORDER BY
	priority,
	seq
