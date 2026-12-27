INSERT INTO
	computation (
		account_id,
		batch_id,
		source_file_id,
		model_choice_key,
		model_version,
		state,
		reason,
		reused_from,
		done_at,
		next_attempt_at,
		app_version
	)
SELECT
	?1,
	s.batch_id,
	s.id,
	?3,
	?4,
	CASE
		WHEN ?8 IS NULL THEN 'queued'
		ELSE 'done'
	END,
	CASE
		WHEN ?8 IS NULL THEN NULL
		ELSE 'reused'
	END,
	?8,
	CASE
		WHEN ?8 IS NULL THEN NULL
		ELSE ?5
	END,
	?5,
	?6
FROM
	source_file s
WHERE
	s.id = ?2
	AND s.account_id = ?1
	AND s.batch_id = ?7
RETURNING
	id
