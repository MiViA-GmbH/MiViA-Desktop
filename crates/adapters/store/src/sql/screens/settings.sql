SELECT
	json
FROM
	settings
WHERE
	scope = ?1
	AND ifnull (account_id, 0) = 0
