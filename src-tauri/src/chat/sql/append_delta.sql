UPDATE turns SET assistant_text=assistant_text || ?1 WHERE id=?2 AND state='running'
AND length(CAST(assistant_text AS BLOB)) + length(CAST(?1 AS BLOB)) <= 262144;
