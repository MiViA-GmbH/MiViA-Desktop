SELECT
	model_choice_key AS choice_key,
	started_at,
	server_offset_ms
FROM
	submit_attempt
WHERE
	KEY = ?1
	AND account_id = ?2
