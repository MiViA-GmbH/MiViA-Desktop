INSERT INTO
	report_member (report_id, seq, computation_id, label, omitted)
SELECT
	?1,
	?2,
	c.id,
	?4,
	?6
FROM
	computation c
WHERE
	c.id = ?3
	AND c.account_id = ?5
