SELECT
	s.path,
	s.label,
	s.size,
	s.mtime,
	lower(hex(s.fingerprint)),
	s.state || ifnull ('/' || s.reason, ''),
	s.server_image_id,
	c.id,
	c.server_job_id,
	c.result_id,
	m.model_id,
	json_extract(m.names, '$.en'),
	c.model_version,
	c.result_model_version,
	m.customization_id,
	(
		SELECT
			json_extract(k.names, '$.en')
		FROM
			model_catalogue k
		WHERE
			k.account_id = c.account_id
			AND k.model_id = m.model_id
			AND k.customization_id = m.customization_id
	),
	c.state,
	c.reason,
	c.reused_from,
	o.done_at,
	c.superseded_by,
	c.submitted_at,
	c.done_at,
	c.app_version,
	c.server_version,
	(
		SELECT
			group_concat (rm.report_id, ' ')
		FROM
			report_member rm
		WHERE
			rm.computation_id = c.id
	)
FROM
	source_file s INDEXED BY source_file_by_batch
	LEFT JOIN computation c ON c.source_file_id = s.id
	LEFT JOIN batch_model_choice m ON m.batch_id = c.batch_id
	AND m.model_choice_key = c.model_choice_key
	LEFT JOIN computation o ON o.id = c.reused_from
WHERE
	s.batch_id = ?1
ORDER BY
	s.arrival_seq,
	c.model_choice_key,
	c.id
