UPDATE
	batch
SET
	last_member_at = max(ifnull (last_member_at, 0), ?2)
WHERE
	id = ?1
	AND open = 1
