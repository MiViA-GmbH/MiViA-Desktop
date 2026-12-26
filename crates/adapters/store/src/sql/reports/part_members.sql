SELECT
	member.seq AS seq,
	coalesce(computation.server_job_id, reused.server_job_id) AS job_id,
	member.label AS label
FROM
	report_member member
	JOIN computation ON computation.id = member.computation_id
	LEFT JOIN computation reused ON reused.id = computation.reused_from
WHERE
	member.report_id = ?1
	AND member.seq > ?2
	AND member.seq <= ?3
	AND member.omitted IS NULL
ORDER BY
	member.seq
