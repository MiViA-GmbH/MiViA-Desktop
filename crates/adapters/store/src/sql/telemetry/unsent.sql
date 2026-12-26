SELECT
	count(*),
	ifnull(sum(length(payload)), 0),
	min(recorded_at)
FROM
	telemetry_event
WHERE
	sent_at IS NULL
