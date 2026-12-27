UPDATE
	report_part
SET
	server_report_id = ?2,
	attempts = 0,
	next_poll_at = ?3
WHERE
	id = ?1
