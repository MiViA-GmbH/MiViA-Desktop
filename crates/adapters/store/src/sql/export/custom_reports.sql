SELECT
	r.id,
	p.server_report_id,
	r.kind,
	r.custom_name,
	r.batch_id,
	(
		SELECT
			json_extract(x.names, '$.en')
		FROM
			batch_model_choice x
		WHERE
			x.model_choice_key = r.model_choice_key
			AND x.batch_id = COALESCE(
				r.batch_id,
				(
					SELECT
						c.batch_id
					FROM
						report_member rm
						JOIN computation c ON c.id = rm.computation_id
					WHERE
						rm.report_id = r.id
					ORDER BY
						rm.seq
					LIMIT
						1
				)
			)
	),
	substr(
		r.model_choice_key,
		instr(r.model_choice_key, ':') + 1
	),
	(
		SELECT
			o.server_report_id
		FROM
			report_part o
		WHERE
			o.report_id = r.replaces
			AND o.part_no = 1
			AND o.format = p.format
	),
	r.replaced_by,
	p.part_no,
	p.part_count,
	p.format,
	r.language,
	r.decimal_separator,
	r.timezone,
	p.member_to - p.member_from,
	(
		SELECT
			count(*)
		FROM
			report_member m
		WHERE
			m.report_id = r.id
			AND m.omitted IS NOT NULL
	),
	p.requested_at,
	p.saved_at,
	p.saved_path,
	p.file_path,
	lower(hex(p.sha256)),
	p.size,
	p.state || ifnull ('/' || p.error, ''),
	r.stale,
	p.moved_to_replaced_at,
	p.app_version,
	p.server_version
FROM
	report r INDEXED BY report_custom
	JOIN report_part p ON p.report_id = r.id
WHERE
	r.account_id = ?1
	AND r.kind = 'custom'
	AND r.deleted_at IS NULL
ORDER BY
	r.created_at,
	r.id,
	p.format DESC,
	p.part_no
