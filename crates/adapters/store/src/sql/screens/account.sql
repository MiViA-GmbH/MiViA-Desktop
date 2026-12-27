SELECT
	display_name AS "displayName",
	server_url AS "serverUrl",
	server_account_id AS "serverAccountId",
	email,
	issued_key_id IS NOT NULL AS "issuedKey"
FROM
	account
WHERE
	id = ?1
