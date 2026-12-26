SELECT
	display_name,
	server_url,
	server_account_id,
	email,
	issued_key_id IS NOT NULL
FROM
	account
WHERE
	id = ?1
