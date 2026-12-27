SELECT
	count(*) AS events,
	ifnull (sum(length(payload)), 0) AS bytes,
	min(recorded_at) AS oldest_at
FROM
	telemetry_event
WHERE
	sent_at IS NULL
