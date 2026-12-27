SELECT
	part.id AS part_id,
	part.format AS format,
	part.part_no AS part_no,
	part.part_count AS part_count,
	part.staging_path AS staging_path,
	part.size AS size,
	part.sha256 AS sha256,
	part.intended_name AS intended_path,
	report.language AS language,
	report.folder AS own_folder,
	NULLIF(report.update_no, 0) AS update_no,
	COALESCE(report.custom_name, series.label) AS label,
	COALESCE(series.closed_at, report.created_at) AS closed_at,
	COALESCE(
		model.names,
		json_object('en', report.model_id, 'de', report.model_id)
	) AS analysis_names,
	CASE
		WHEN report.customization_id <> ''
		AND (
			report.batch_id IS NULL
			OR folder.variant_in_file_name
			OR (
				SELECT
					count(*) > 1
				FROM
					batch_model_choice choice
				WHERE
					choice.batch_id = report.batch_id
					AND choice.model_id = report.model_id
			)
		) THEN COALESCE(
			variant.names,
			json_object(
				'en',
				report.customization_id,
				'de',
				report.customization_id
			)
		)
	END AS variant_names,
	json_extract(series.report_settings, '$.oneOffFolder') AS one_off_folder,
	folder.path AS watched_folder,
	folder.report_folder_mode AS folder_mode,
	folder.report_folder_name AS subfolder_name,
	folder.report_folder_path AS custom_folder,
	folder.probe_result AS probe_result,
	(
		SELECT
			image.path
		FROM
			source_file image
		WHERE
			image.batch_id = report.batch_id
		ORDER BY
			image.arrival_seq
		LIMIT
			1
	) AS first_member
FROM
	report_part part
	JOIN (
		SELECT
			id,
			account_id,
			batch_id,
			custom_name,
			language,
			folder,
			update_no,
			created_at,
			substr(
				model_choice_key,
				1,
				instr(model_choice_key, ':') - 1
			) AS model_id,
			substr(
				model_choice_key,
				instr(model_choice_key, ':') + 1
			) AS customization_id
		FROM
			report
	) report ON report.id = part.report_id
	LEFT JOIN batch series ON series.id = report.batch_id
	LEFT JOIN watched_folder folder ON folder.id = series.folder_id
	LEFT JOIN model_catalogue model ON model.account_id = report.account_id
	AND model.model_id = report.model_id
	AND model.customization_id = ''
	LEFT JOIN model_catalogue variant ON variant.account_id = report.account_id
	AND variant.model_id = report.model_id
	AND variant.customization_id = report.customization_id
WHERE
	part.id = ?1
	AND report.account_id = ?2
