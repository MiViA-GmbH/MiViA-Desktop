SELECT
	seq,
	day,
	day_events AS events
FROM
	telemetry_counter
WHERE
	id = 1
