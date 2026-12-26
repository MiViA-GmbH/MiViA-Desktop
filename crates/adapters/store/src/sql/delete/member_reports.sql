SELECT DISTINCT
	r.id
FROM
	computation c
	JOIN report_member m ON m.computation_id = c.id
	JOIN report r ON r.id = m.report_id
WHERE
	c.source_file_id IN (
		SELECT
			value
		FROM
			json_each(?1)
	)
	AND r.deleted_at IS NULL
