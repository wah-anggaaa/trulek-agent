DELETE FROM projects
WHERE id NOT IN (SELECT id FROM projects ORDER BY opened_order DESC LIMIT 20)
AND id NOT IN (SELECT project_id FROM sessions WHERE project_id IS NOT NULL);
