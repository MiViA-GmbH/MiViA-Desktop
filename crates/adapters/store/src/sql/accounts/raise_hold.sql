INSERT INTO
	account_hold (account_id, reason, since, next_probe_at)
VALUES
	(?1, ?2, ?3, ?4)
ON CONFLICT
	(account_id, reason)
DO UPDATE SET
	next_probe_at = excluded.next_probe_at
