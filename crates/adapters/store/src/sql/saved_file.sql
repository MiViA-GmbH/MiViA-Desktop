SELECT
  part.file_path AS path,
  part.size AS size,
  part.sha256 AS sha256
FROM report_part part
JOIN report ON report.id = part.report_id
WHERE part.id = ?1
  AND report.account_id = ?2
  AND part.state = 'saved'
  AND part.file_path IS NOT NULL
  AND part.sha256 IS NOT NULL
