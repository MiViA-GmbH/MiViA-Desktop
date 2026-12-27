INSERT INTO
	model_catalogue (
		account_id,
		model_id,
		customization_id,
		names,
		available,
		seen_at
	)
VALUES
	(?1, ?2, ?3, ?4, 1, ?5)
ON CONFLICT
	(account_id, model_id, customization_id)
DO UPDATE SET
	names = excluded.names,
	available = 1,
	seen_at = excluded.seen_at
