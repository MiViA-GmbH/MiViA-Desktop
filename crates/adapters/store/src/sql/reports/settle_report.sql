UPDATE
	report
SET
	formats = ?2,
	language = ?3,
	decimal_separator = ?4,
	include_images = ?5,
	timezone = ?6,
	state = ?7
WHERE
	id = ?1
