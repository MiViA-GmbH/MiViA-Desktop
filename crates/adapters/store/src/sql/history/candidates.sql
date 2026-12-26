SELECT
	c.id,
	c.batch_id,
	c.model_choice_key,
	s.label,
	s.arrival_seq,
	c.state,
	c.reason,
	s.state = 'rejected',
	c.done_at
FROM
	computation c INDEXED BY computation_by_batch
	JOIN source_file s ON s.id = c.source_file_id
WHERE
	c.batch_id = ?1
	AND c.account_id = ?2
