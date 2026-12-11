-- Contador global de cambios: la interfaz lo consulta para refrescarse cuando
-- otro proceso (por ejemplo el servidor MCP) modifica la base de datos.
CREATE TABLE meta (
    id  INTEGER PRIMARY KEY CHECK (id = 1),
    rev INTEGER NOT NULL DEFAULT 0
);
INSERT INTO meta (id, rev) VALUES (1, 0);

CREATE TABLE spaces (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    name       TEXT NOT NULL,
    color      TEXT NOT NULL DEFAULT '#14b8a6',
    position   REAL NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE lists (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    space_id   INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    position   REAL NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX lists_space_idx ON lists(space_id);

CREATE TABLE statuses (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    list_id  INTEGER NOT NULL REFERENCES lists(id) ON DELETE CASCADE,
    name     TEXT NOT NULL,
    color    TEXT NOT NULL DEFAULT '#94a3b8',
    position REAL NOT NULL DEFAULT 0,
    is_done  INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX statuses_list_idx ON statuses(list_id);

CREATE TABLE tasks (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    list_id     INTEGER NOT NULL REFERENCES lists(id) ON DELETE CASCADE,
    parent_id   INTEGER REFERENCES tasks(id) ON DELETE CASCADE,
    status_id   INTEGER NOT NULL REFERENCES statuses(id),
    title       TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    -- 0 = sin prioridad, 1 = urgente, 2 = alta, 3 = normal, 4 = baja
    priority    INTEGER NOT NULL DEFAULT 0,
    due_date    TEXT,
    tags        TEXT NOT NULL DEFAULT '[]',
    position    REAL NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX tasks_list_idx ON tasks(list_id);
CREATE INDEX tasks_parent_idx ON tasks(parent_id);
CREATE INDEX tasks_status_idx ON tasks(status_id);

CREATE TABLE comments (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id    INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    author     TEXT NOT NULL DEFAULT 'yo',
    body       TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX comments_task_idx ON comments(task_id);

CREATE TRIGGER spaces_ai AFTER INSERT ON spaces BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER spaces_au AFTER UPDATE ON spaces BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER spaces_ad AFTER DELETE ON spaces BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER lists_ai AFTER INSERT ON lists BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER lists_au AFTER UPDATE ON lists BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER lists_ad AFTER DELETE ON lists BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER statuses_ai AFTER INSERT ON statuses BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER statuses_au AFTER UPDATE ON statuses BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER statuses_ad AFTER DELETE ON statuses BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER tasks_ai AFTER INSERT ON tasks BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER tasks_au AFTER UPDATE ON tasks BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER tasks_ad AFTER DELETE ON tasks BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER comments_ai AFTER INSERT ON comments BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER comments_au AFTER UPDATE ON comments BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER comments_ad AFTER DELETE ON comments BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;

-- Datos iniciales para que la app no arranque vacía.
INSERT INTO spaces (id, name, color, position) VALUES (1, 'Personal', '#14b8a6', 1);
INSERT INTO lists (id, space_id, name, position) VALUES (1, 1, 'Tareas', 1);
INSERT INTO statuses (list_id, name, color, position, is_done) VALUES
    (1, 'Por hacer',   '#94a3b8', 1, 0),
    (1, 'En progreso', '#3b82f6', 2, 0),
    (1, 'Hecho',       '#22c55e', 3, 1);
