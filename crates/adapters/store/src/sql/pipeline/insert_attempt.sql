INSERT INTO
	submit_attempt (
		KEY,
		account_id,
		model_choice_key,
		image_ids,
		started_at,
		server_offset_ms
	)
VALUES
	(?1, ?2, ?3, ?4, ?5, ?6)
ON CONFLICT
	(KEY) DO NOTHING
