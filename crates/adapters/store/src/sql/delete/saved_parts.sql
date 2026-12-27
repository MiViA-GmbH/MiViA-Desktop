SELECT
	id,
	file_path AS path,
	max(size, 0) AS size,
	sha256
FROM
	report_part
WHERE
	report_id IN (
		SELECT
			value
		FROM
			json_each(?1)
	)
	AND state = 'saved'
	AND file_path IS NOT NULL
	AND size IS NOT NULL
	AND sha256 IS NOT NULL
ORDER BY
	id
