DELETE FROM
	telemetry_event
WHERE
	seq IN (
		SELECT
			seq
		FROM
			telemetry_event
		WHERE
			sent_at IS NULL
			AND priority = ?1
		ORDER BY
			seq
		LIMIT
			?2
	)
