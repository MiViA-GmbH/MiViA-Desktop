INSERT INTO
	report (
		account_id,
		kind,
		batch_id,
		model_choice_key,
		custom_name,
		order_by,
		formats,
		language,
		decimal_separator,
		include_images,
		timezone,
		state,
		replaces,
		update_no,
		folder,
		created_at,
		app_version
	)
SELECT
	account_id,
	kind,
	batch_id,
	model_choice_key,
	custom_name,
	order_by,
	formats,
	language,
	decimal_separator,
	include_images,
	timezone,
	'creating',
	id,
	update_no + 1,
	folder,
	?2,
	app_version
FROM
	report
WHERE
	id = ?1
RETURNING
	id
