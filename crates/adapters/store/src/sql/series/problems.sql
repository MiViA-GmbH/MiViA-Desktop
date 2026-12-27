SELECT
	problems,
	reports_problem,
	reports_stale
FROM
	batch
WHERE
	id = ?1
