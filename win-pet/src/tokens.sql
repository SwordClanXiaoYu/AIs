-- Daily CC Switch request totals, including cached input exactly once.
WITH bounds AS (
  SELECT CAST(strftime('%s','now','localtime','start of day','utc') AS INTEGER) AS lo,
         CAST(strftime('%s','now','localtime','start of day','+1 day','utc') AS INTEGER) AS hi
)
SELECT app_type, count(*),
       sum(coalesce(input_tokens,0)
           + CASE WHEN input_token_semantics=2 THEN coalesce(cache_read_tokens,0) ELSE 0 END
           + CASE WHEN input_token_semantics=1 THEN 0 ELSE coalesce(cache_creation_tokens,0) END),
       sum(coalesce(output_tokens,0)),
       sum(CASE WHEN status_code>=400 OR length(error_message)>0 THEN 1 ELSE 0 END)
FROM bounds CROSS JOIN proxy_request_logs
WHERE (created_at>=lo AND created_at<hi)
   OR (created_at>=lo*1000 AND created_at<hi*1000)
GROUP BY app_type
