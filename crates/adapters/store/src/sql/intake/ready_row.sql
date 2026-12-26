SELECT
	image.batch_id AS series,
	series.folder_id AS folder,
	image.path AS path,
	image.fingerprint AS old_content,
	image.copy_of AS copy_of
FROM
	source_file image
	JOIN batch series ON series.id = image.batch_id
WHERE
	image.id = ?1
	AND image.account_id = ?2
