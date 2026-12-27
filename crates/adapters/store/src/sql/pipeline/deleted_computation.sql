SELECT
	b.delete_on_server
FROM
	computation c
	JOIN batch b ON b.id = c.batch_id
WHERE
	c.id = ?1
	AND c.account_id = ?2
	AND c.state = 'cancelled'
	AND b.deleted_at IS NOT NULL
