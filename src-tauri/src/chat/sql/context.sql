SELECT user_text,assistant_text FROM turns
WHERE session_id=?1 AND state='completed' ORDER BY ordinal DESC LIMIT 40;
