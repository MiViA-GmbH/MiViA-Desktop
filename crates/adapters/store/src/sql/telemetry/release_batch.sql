UPDATE
	telemetry_event
SET
	batch_id = NULL
WHERE
	batch_id = ?1
	AND sent_at IS NULL
