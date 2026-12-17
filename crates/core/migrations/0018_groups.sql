-- Fase 5.5: grupos de usuarios por workspace y permisos concedidos a grupos.
CREATE TABLE workspace_groups (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    created_by   INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE UNIQUE INDEX workspace_groups_name_idx ON workspace_groups(workspace_id, lower(name));

CREATE TABLE group_members (
    group_id   INTEGER NOT NULL REFERENCES workspace_groups(id) ON DELETE CASCADE,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (group_id, user_id)
);
CREATE INDEX group_members_user_idx ON group_members(user_id);

-- permission_grants admite ahora también subject_type = 'group' (subject_id = group_id).
ALTER TABLE permission_grants RENAME TO permission_grants_old;
CREATE TABLE permission_grants (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    permission   TEXT NOT NULL,
    subject_type TEXT NOT NULL CHECK (subject_type IN ('workspace', 'member', 'group')),
    subject_id   INTEGER NOT NULL DEFAULT 0,
    space_id     INTEGER REFERENCES spaces(id) ON DELETE CASCADE,
    created_by   INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
INSERT INTO permission_grants (id, workspace_id, permission, subject_type, subject_id, space_id, created_by, created_at)
SELECT id, workspace_id, permission, subject_type, subject_id, space_id, created_by, created_at FROM permission_grants_old;
DROP TABLE permission_grants_old;
CREATE UNIQUE INDEX permission_grants_unique
    ON permission_grants(workspace_id, permission, subject_type, subject_id, IFNULL(space_id, 0));
CREATE INDEX permission_grants_ws_idx ON permission_grants(workspace_id, permission);
