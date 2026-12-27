INSERT INTO
	account (
		server_url,
		server_account_id,
		display_name,
		email,
		issued_key_id
	)
VALUES
	(?1, ?2, ?3, ?4, ?5)
ON CONFLICT
	(server_url, server_account_id)
DO UPDATE SET
	display_name = excluded.display_name,
	email = excluded.email,
	issued_key_id = excluded.issued_key_id
RETURNING
	id
