INSERT INTO
	history_event (
		at,
		tz,
		windows_user,
		account_id,
		batch_id,
		report_id,
		ACTION,
		TRIGGER,
		before_json,
		after_json
	)
VALUES
	(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
