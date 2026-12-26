INSERT INTO
	watched_folder (
		account_id,
		path,
		path_key,
		position,
		quiet_period,
		label_rule,
		report_settings,
		report_folder_mode,
		report_folder_name,
		report_folder_path
	)
VALUES
	(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
RETURNING
	id
