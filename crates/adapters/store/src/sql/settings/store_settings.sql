INSERT INTO
	settings (scope, version, json)
VALUES
	(?1, ?2, ?3)
ON CONFLICT
	(scope, ifnull (account_id, 0))
DO UPDATE SET
	version = ?2,
	json = ?3
