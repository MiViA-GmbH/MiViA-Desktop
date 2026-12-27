INSERT INTO
	ledger_path (
		folder_id,
		path,
		fingerprint,
		size,
		mtime,
		seen_at
	)
VALUES
	(?1, ?2, ?3, ?4, ?5, ?6)
ON CONFLICT
	(folder_id, path)
DO UPDATE SET
	fingerprint = excluded.fingerprint,
	size = excluded.size,
	mtime = excluded.mtime,
	seen_at = excluded.seen_at
