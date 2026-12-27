UPDATE
	report_part
SET
	state = 'failed',
	error = 'discarded'
WHERE
	report_id IN (
		SELECT
			value
		FROM
			json_each(?1)
	)
	AND state IN ('requested', 'not_saved')
