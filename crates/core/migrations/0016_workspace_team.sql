-- Fase 5.3: equipo a nivel de workspace, acceso por espacio e invitaciones de workspace.
--
-- - Un miembro normal de workspace solo ve los espacios con acceso explícito (space_members) o
--   marcando «todos los espacios» (workspace_members.all_spaces).
-- - Los propietarios y administradores del workspace ven todos sus espacios automáticamente.
-- - La vista effective_space_members unifica ambos casos para las comprobaciones de acceso.

ALTER TABLE workspace_members ADD COLUMN all_spaces INTEGER NOT NULL DEFAULT 0;

CREATE VIEW effective_space_members AS
SELECT
    s.id AS space_id,
    wm.user_id AS user_id,
    CASE
        WHEN wm.role IN ('owner', 'admin') THEN 'owner'
        ELSE COALESCE(sm.role, CASE WHEN wm.all_spaces = 1 THEN 'editor' END)
    END AS role
FROM spaces s
JOIN workspace_members wm ON wm.workspace_id = s.workspace_id
LEFT JOIN space_members sm ON sm.space_id = s.id AND sm.user_id = wm.user_id
WHERE wm.role IN ('owner', 'admin') OR wm.all_spaces = 1 OR sm.user_id IS NOT NULL;

-- Invitaciones por enlace al workspace: rol de workspace, acceso a todos o a espacios concretos,
-- y un solo uso con caducidad (como las anteriores, solo se guarda el hash del token).
CREATE TABLE workspace_invites (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    token_hash  TEXT NOT NULL UNIQUE,
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    role        TEXT NOT NULL CHECK (role IN ('owner', 'admin', 'member')),
    all_spaces  INTEGER NOT NULL DEFAULT 0,
    person_id   INTEGER REFERENCES users(id) ON DELETE CASCADE,
    created_by  INTEGER REFERENCES users(id) ON DELETE SET NULL,
    expires_at  TEXT NOT NULL,
    used_by     INTEGER REFERENCES users(id) ON DELETE SET NULL,
    used_at     TEXT,
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX workspace_invites_workspace_idx ON workspace_invites(workspace_id);

-- Espacios concretos concedidos por una invitación (con su rol dentro del espacio).
CREATE TABLE workspace_invite_spaces (
    invite_id INTEGER NOT NULL REFERENCES workspace_invites(id) ON DELETE CASCADE,
    space_id  INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    role      TEXT NOT NULL CHECK (role IN ('owner', 'editor')) DEFAULT 'editor',
    PRIMARY KEY (invite_id, space_id)
);
CREATE INDEX workspace_invite_spaces_space_idx ON workspace_invite_spaces(space_id);

-- Las invitaciones antiguas por espacio se conservan como invitaciones de workspace con acceso
-- a ese espacio (mismo enlace y misma caducidad).
INSERT INTO workspace_invites (id, token_hash, workspace_id, role, all_spaces, person_id, created_by, expires_at, used_by, used_at, created_at)
SELECT i.id, i.token_hash, s.workspace_id, 'member', 0, i.person_id, i.created_by, i.expires_at, i.used_by, i.used_at, i.created_at
FROM invites i JOIN spaces s ON s.id = i.space_id;
INSERT INTO workspace_invite_spaces (invite_id, space_id, role)
SELECT id, space_id, role FROM invites;
DROP TABLE invites;
