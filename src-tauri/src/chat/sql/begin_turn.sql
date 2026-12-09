INSERT INTO turns(id,session_id,ordinal,state,user_text)
VALUES (?1,?2,(SELECT COALESCE(MAX(ordinal),0)+1 FROM turns WHERE session_id=?2),'running',?3);
