SELECT
	id,
	path,
	active,
	quiet_period,
	label_rule,
	missing_since,
	report_folder_mode,
	report_folder_name,
	report_folder_path,
	probe_result,
	waiting_network_since,
	marker_conflict,
	marker_dismissed
FROM
	watched_folder
WHERE
	account_id = ?1
	AND removed_at IS NULL
ORDER BY
	position,
	id
