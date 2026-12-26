SELECT
	c.superseded_by,
	c.state,
	c.reason,
	s.state = 'rejected'
FROM
	computation c
	JOIN source_file s ON s.id = c.source_file_id
WHERE
	c.id = ?1
