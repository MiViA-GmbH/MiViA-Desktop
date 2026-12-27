SELECT
	id,
	kind = 'image' AS is_image,
	server_id
FROM
	server_cleanup
WHERE
	account_id = ?1
ORDER BY
	id
LIMIT
	50
