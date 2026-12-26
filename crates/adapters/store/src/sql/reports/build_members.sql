SELECT
	c.id,
	c.state,
	c.reason,
	s.label,
	s.arrival_seq,
	s.state = 'rejected'
FROM
	computation c
	JOIN source_file s ON s.id = c.source_file_id
WHERE
	c.batch_id = ?1
	AND c.model_choice_key = ?2
	AND c.account_id = ?3
