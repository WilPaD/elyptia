-- Personas sin acceso: traídas de otra herramienta (ClickUp, un CSV…) para conservar a quién
-- estaba asignada cada tarea, su tiempo y sus comentarios. No pueden entrar hasta que se les
-- ponga contraseña (`elyptia-server user passwd`).
ALTER TABLE users ADD COLUMN can_login INTEGER NOT NULL DEFAULT 1;
