SELECT
	id,
	path,
	position,
	active,
	missing_since IS NOT NULL AS missing,
	quiet_period AS quiet_ms,
	report_folder_mode,
	report_folder_name,
	report_folder_path,
	waiting_network_since AS waiting_since,
	marker_conflict
FROM
	watched_folder
WHERE
	account_id = ?1
	AND removed_at IS NULL
ORDER BY
	position,
	id
