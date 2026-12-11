-- Fase 1: usuarios, pertenencia a espacios, sesiones, tokens y autoría.

CREATE TABLE users (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    username      TEXT NOT NULL UNIQUE COLLATE NOCASE,
    name          TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    -- El primer usuario administra el servidor (cuentas, copias de seguridad).
    is_admin      INTEGER NOT NULL DEFAULT 0,
    created_at    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

-- Los espacios son la unidad de acceso: cada usuario ve los espacios de los que es miembro.
CREATE TABLE space_members (
    space_id INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    user_id  INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role     TEXT NOT NULL CHECK (role IN ('owner', 'editor')),
    PRIMARY KEY (space_id, user_id)
);
CREATE INDEX space_members_user_idx ON space_members(user_id);

-- Sesiones del navegador. Solo se guarda el SHA-256 del secreto de la cookie.
CREATE TABLE sessions (
    id           TEXT PRIMARY KEY,
    user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    user_agent   TEXT NOT NULL DEFAULT '',
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    last_seen_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    expires_at   TEXT NOT NULL
);
CREATE INDEX sessions_user_idx ON sessions(user_id);

-- Tokens de API para agentes y scripts (uno por agente, revocables).
CREATE TABLE api_tokens (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id      INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    token_hash   TEXT NOT NULL UNIQUE,
    prefix       TEXT NOT NULL,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    last_used_at TEXT
);
CREATE INDEX api_tokens_user_idx ON api_tokens(user_id);

-- Intentos de inicio de sesión fallidos, para frenar ataques de fuerza bruta.
CREATE TABLE login_failures (
    username     TEXT PRIMARY KEY COLLATE NOCASE,
    count        INTEGER NOT NULL DEFAULT 0,
    locked_until TEXT,
    last_at      TEXT NOT NULL
);

-- Instrucciones para agentes, por espacio.
ALTER TABLE spaces ADD COLUMN agent_instructions TEXT NOT NULL DEFAULT '';

-- Autoría: quién creó/cambió cada tarea y a través de qué agente (NULL = la interfaz).
ALTER TABLE tasks ADD COLUMN created_by  INTEGER REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE tasks ADD COLUMN updated_by  INTEGER REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE tasks ADD COLUMN created_via TEXT;
ALTER TABLE tasks ADD COLUMN updated_via TEXT;

ALTER TABLE comments ADD COLUMN user_id INTEGER REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE comments ADD COLUMN via     TEXT;

CREATE TRIGGER space_members_ai AFTER INSERT ON space_members BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER space_members_ad AFTER DELETE ON space_members BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
