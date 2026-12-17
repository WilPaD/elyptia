-- Fase 5.4: permisos funcionales por workspace (además de los roles).
-- Por ahora los permisos concedibles son funcionalidades que no tienen por qué venir de un rol
-- (p. ej. crear espacios para un miembro concreto, o en el futuro crear ramas Git).
CREATE TABLE permission_grants (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    permission   TEXT NOT NULL,
    subject_type TEXT NOT NULL CHECK (subject_type IN ('workspace', 'member')),
    -- 0 cuando subject_type = 'workspace'; user_id cuando es 'member'.
    subject_id   INTEGER NOT NULL DEFAULT 0,
    -- NULL = en todo el workspace; un espacio concreto para permisos limitados a un espacio.
    space_id     INTEGER REFERENCES spaces(id) ON DELETE CASCADE,
    created_by   INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE UNIQUE INDEX permission_grants_unique
    ON permission_grants(workspace_id, permission, subject_type, subject_id, IFNULL(space_id, 0));
CREATE INDEX permission_grants_ws_idx ON permission_grants(workspace_id, permission);
