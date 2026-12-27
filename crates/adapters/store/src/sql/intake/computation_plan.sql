SELECT
	image.batch_id AS series,
	choice.model_choice_key AS choice_key,
	series.app_version AS app_version,
	known.computation_id AS known_computation,
	ifnull (computation.state = 'done', 0) AS known_is_done
FROM
	source_file image
	JOIN batch series ON series.id = image.batch_id
	JOIN batch_model_choice choice ON choice.batch_id = image.batch_id
	LEFT JOIN ledger_entry known ON known.folder_id = series.folder_id
	AND known.fingerprint = image.fingerprint
	AND known.model_choice_key = choice.model_choice_key
	LEFT JOIN computation ON computation.id = known.computation_id
WHERE
	image.id = ?1
ORDER BY
	choice.model_choice_key
