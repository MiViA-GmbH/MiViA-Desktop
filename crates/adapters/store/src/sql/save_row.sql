SELECT
  p.id AS part_id,
  p.format AS format,
  p.part_no AS part_no,
  p.part_count AS part_count,
  p.staging_path AS staging_path,
  p.size AS size,
  p.sha256 AS sha256,
  p.intended_name AS intended_path,
  r.language AS language,
  r.folder AS own_folder,
  NULLIF(r.update_no, 0) AS update_no,
  COALESCE(r.custom_name, b.label) AS label,
  COALESCE(b.closed_at, r.created_at) AS closed_at,
  COALESCE(
    model.names,
    json_object('en', r.model_id, 'de', r.model_id)
  ) AS analysis_names,
  CASE
    WHEN r.customization_id <> '' AND (
      r.batch_id IS NULL
      OR f.variant_in_file_name
      OR (
        SELECT count(*) > 1
        FROM batch_model_choice c
        WHERE c.batch_id = r.batch_id AND c.model_id = r.model_id
      )
    ) THEN COALESCE(
      variant.names,
      json_object('en', r.customization_id, 'de', r.customization_id)
    )
  END AS variant_names,
  json_extract(b.report_settings, '$.oneOffFolder') AS one_off_folder,
  f.path AS watched_folder,
  f.report_folder_mode AS folder_mode,
  f.report_folder_name AS subfolder_name,
  f.report_folder_path AS custom_folder,
  f.probe_result AS probe_result,
  (
    SELECT s.path
    FROM source_file s
    WHERE s.batch_id = r.batch_id
    ORDER BY s.arrival_seq
    LIMIT 1
  ) AS first_member
FROM report_part p
JOIN (
  SELECT
    *,
    substr(model_choice_key, 1, instr(model_choice_key, ':') - 1) AS model_id,
    substr(model_choice_key, instr(model_choice_key, ':') + 1) AS customization_id
  FROM report
) r ON r.id = p.report_id
LEFT JOIN batch b ON b.id = r.batch_id
LEFT JOIN watched_folder f ON f.id = b.folder_id
LEFT JOIN model_catalogue model
  ON model.account_id = r.account_id
  AND model.model_id = r.model_id
  AND model.customization_id = ''
LEFT JOIN model_catalogue variant
  ON variant.account_id = r.account_id
  AND variant.model_id = r.model_id
  AND variant.customization_id = r.customization_id
WHERE p.id = ?1 AND r.account_id = ?2
