UPDATE
	computation
SET
	state = ?2,
	reason = ?3,
	next_attempt_at = CASE
		WHEN ?2 IN ('queued', 'submitting') THEN ?4
		ELSE next_attempt_at
	END,
	next_poll_at = CASE
		WHEN ?2 = 'computing' THEN ?4
		ELSE next_poll_at
	END,
	done_at = CASE
		WHEN ?2 = 'done' THEN ?4
		ELSE done_at
	END
WHERE
	id = ?1
