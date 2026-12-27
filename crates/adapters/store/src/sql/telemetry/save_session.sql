INSERT INTO
	telemetry_session (session_id, resource)
VALUES
	(?1, ?2)
ON CONFLICT
	(session_id)
DO UPDATE SET
	resource = ?2
