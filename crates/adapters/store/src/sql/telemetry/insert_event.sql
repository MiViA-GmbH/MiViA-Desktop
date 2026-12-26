INSERT INTO
	telemetry_event (
		seq,
		session_id,
		account_id,
		recorded_at,
		name,
		category,
		priority,
		payload
	)
VALUES
	(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
