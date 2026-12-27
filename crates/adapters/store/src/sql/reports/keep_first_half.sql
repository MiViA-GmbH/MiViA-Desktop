UPDATE
	report_part
SET
	member_to = ?2,
	split = 1,
	server_report_id = NULL,
	next_attempt_at = 0
WHERE
	id = ?1
