INSERT INTO
	batch (
		account_id,
		origin,
		folder_id,
		batch_key,
		label,
		label_sort,
		OPEN,
		opened_at,
		sort_at,
		report_settings,
		app_version
	)
VALUES
	(?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, ?8, ?9, ?10)
RETURNING
	id
