SELECT
  id,
  file_path AS path,
  size,
  sha256
FROM report_part
WHERE report_id = ?1
  AND state = 'saved'
  AND file_path IS NOT NULL
ORDER BY part_no, format
