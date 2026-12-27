SELECT DISTINCT
	x.job
FROM
	(
		SELECT
			c.id AS origin,
			c.server_job_id AS job
		FROM
			computation c
		WHERE
			c.source_file_id IN (
				SELECT
					value
				FROM
					json_each(?1)
			)
			AND c.server_job_id IS NOT NULL
		UNION
		SELECT
			o.id,
			o.server_job_id
		FROM
			computation c
			JOIN computation o ON o.id = c.reused_from
			JOIN batch ob ON ob.id = o.batch_id
		WHERE
			c.source_file_id IN (
				SELECT
					value
				FROM
					json_each(?1)
			)
			AND o.server_job_id IS NOT NULL
			AND ob.deleted_at IS NOT NULL
	) x
WHERE
	NOT EXISTS (
		SELECT
			1
		FROM
			computation u
			JOIN batch ub ON ub.id = u.batch_id
		WHERE
			u.reused_from = x.origin
			AND ub.deleted_at IS NULL
			AND u.source_file_id NOT IN (
				SELECT
					value
				FROM
					json_each(?1)
			)
	)
ORDER BY
	x.job
