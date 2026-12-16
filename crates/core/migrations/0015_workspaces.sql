-- Fase 5.1: workspaces como nivel superior de los espacios.
--
-- Cada instalación existente pasa a tener un único workspace inicial, «Mi espacio de trabajo»,
-- con todos los espacios que ya había. La visibilidad por espacio se conserva en space_members
-- (cada usuario sigue viendo solo los espacios de los que es miembro); la pertenencia al
-- workspace se añade ahora para las fases siguientes.

CREATE TABLE workspaces (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    name       TEXT NOT NULL,
    color      TEXT NOT NULL DEFAULT '#14b8a6',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

INSERT INTO workspaces (id, name, color) VALUES (1, 'Mi espacio de trabajo', '#14b8a6');

-- Todas las instalaciones existentes tienen al menos el espacio inicial o espacios propios.
-- DEFAULT 1 evita tocar las inserciones actuales mientras la interfaz siga sin selector.
ALTER TABLE spaces ADD COLUMN workspace_id INTEGER NOT NULL DEFAULT 1;
CREATE INDEX spaces_workspace_idx ON spaces(workspace_id);

-- Pertenencia al workspace: los administradores del servidor (y el primer usuario si no hubiera
-- ninguno marcado) quedan como propietarios; el resto de cuentas, como miembros.
CREATE TABLE workspace_members (
    workspace_id INTEGER NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
    user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role         TEXT NOT NULL CHECK (role IN ('owner', 'admin', 'member')),
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (workspace_id, user_id)
);
CREATE INDEX workspace_members_user_idx ON workspace_members(user_id);

INSERT INTO workspace_members (workspace_id, user_id, role)
SELECT 1, u.id,
       CASE
           WHEN u.is_admin = 1 THEN 'owner'
           WHEN u.id = (SELECT MIN(id) FROM users)
                AND NOT EXISTS (SELECT 1 FROM users WHERE is_admin = 1) THEN 'owner'
           ELSE 'member'
       END
FROM users u;

CREATE TRIGGER workspaces_ai AFTER INSERT ON workspaces BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER workspaces_au AFTER UPDATE ON workspaces BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER workspaces_ad AFTER DELETE ON workspaces BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER workspace_members_ai AFTER INSERT ON workspace_members BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER workspace_members_au AFTER UPDATE ON workspace_members BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER workspace_members_ad AFTER DELETE ON workspace_members BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
