SELECT
  p.file_path AS path,
  p.size AS size,
  p.sha256 AS sha256
FROM report_part p
JOIN report r ON r.id = p.report_id
WHERE p.id = ?1
  AND r.account_id = ?2
  AND p.state = 'saved'
  AND p.file_path IS NOT NULL
  AND p.sha256 IS NOT NULL
