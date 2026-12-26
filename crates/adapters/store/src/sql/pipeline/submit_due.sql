SELECT
	computation.id AS id,
	computation.batch_id AS series,
	series.origin = 'one_off' AS one_off,
	series.opened_at AS opened_at,
	image.arrival_seq AS arrival_seq,
	computation.model_choice_key AS choice_key,
	image.server_image_id AS image_id,
	computation.attempts AS attempts
FROM
	computation
	JOIN source_file image ON image.id = computation.source_file_id
	JOIN batch series ON series.id = computation.batch_id
WHERE
	computation.state IN ('queued', 'submitting', 'computing')
	AND computation.state = 'queued'
	AND computation.account_id = ?1
	AND computation.next_attempt_at <= ?2
	AND image.state = 'uploaded'
	AND image.reason IS NULL
	AND computation.id NOT IN (
		SELECT
			value
		FROM
			json_each(?3)
	)
	AND computation.batch_id NOT IN (
		SELECT
			value
		FROM
			json_each(?5)
	)
ORDER BY
	computation.next_attempt_at,
	computation.id
LIMIT
	?4
