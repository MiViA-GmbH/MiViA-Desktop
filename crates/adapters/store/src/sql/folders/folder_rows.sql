SELECT
	id,
	path,
	active,
	quiet_period AS quiet_ms,
	label_rule,
	missing_since,
	waiting_network_since AS waiting_since,
	report_folder_mode,
	report_folder_name,
	report_folder_path,
	probe_result,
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
