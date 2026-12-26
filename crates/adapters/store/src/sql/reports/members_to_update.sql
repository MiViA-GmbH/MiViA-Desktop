SELECT
	member.computation_id AS computation,
	member.label AS label
FROM
	report_member member
	JOIN computation ON computation.id = member.computation_id
	JOIN batch series ON series.id = computation.batch_id
WHERE
	member.report_id = ?1
	AND series.deleted_at IS NULL
ORDER BY
	member.seq
