INSERT INTO sessions(id,project_id,title,locale,access_mode,created_order)
VALUES (?1,?2,?3,?4,?5,(SELECT COALESCE(MAX(created_order),0)+1 FROM sessions));
