-- Fase 3: docs, sprints y puntos, automatizaciones, recordatorios, plantillas y paneles.

-- Cuándo se completó una tarea (para paneles y el burndown de sprints).
ALTER TABLE tasks ADD COLUMN completed_at TEXT;
UPDATE tasks SET completed_at = updated_at
WHERE status_id IN (SELECT id FROM statuses WHERE is_done = 1);

-- ---------- Docs ----------
-- `content` es el documento del editor (JSON de ProseMirror/TipTap);
-- `content_text` es su texto plano, para buscar y para los agentes.
CREATE TABLE docs (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    space_id     INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    title        TEXT NOT NULL,
    content      TEXT NOT NULL DEFAULT '{"type":"doc","content":[]}',
    content_text TEXT NOT NULL DEFAULT '',
    position     REAL NOT NULL DEFAULT 0,
    created_by   INTEGER REFERENCES users(id) ON DELETE SET NULL,
    updated_by   INTEGER REFERENCES users(id) ON DELETE SET NULL,
    created_via  TEXT,
    updated_via  TEXT,
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX docs_space_idx ON docs(space_id);

-- Tareas mencionadas en cada doc (para mostrar "mencionada en" en la tarea).
CREATE TABLE doc_mentions (
    doc_id  INTEGER NOT NULL REFERENCES docs(id) ON DELETE CASCADE,
    task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    PRIMARY KEY (doc_id, task_id)
);
CREATE INDEX doc_mentions_task_idx ON doc_mentions(task_id);

-- ---------- Sprints y puntos ----------
CREATE TABLE sprints (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    space_id   INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    start_date TEXT NOT NULL,
    end_date   TEXT NOT NULL,
    goal       TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    CHECK (end_date >= start_date)
);
CREATE INDEX sprints_space_idx ON sprints(space_id);
ALTER TABLE tasks ADD COLUMN sprint_id INTEGER REFERENCES sprints(id) ON DELETE SET NULL;
ALTER TABLE tasks ADD COLUMN points REAL;

-- ---------- Automatizaciones ----------
-- trigger: {"event": "status_changed", "to": "Hecho"}
-- conditions: [{"field": "priority", "op": "is", "value": "urgent"}]
-- actions: [{"type": "add_comment", "body": "…"}]
CREATE TABLE automations (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    space_id    INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    list_id     INTEGER REFERENCES lists(id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    enabled     INTEGER NOT NULL DEFAULT 1,
    trigger     TEXT NOT NULL,
    conditions  TEXT NOT NULL DEFAULT '[]',
    actions     TEXT NOT NULL DEFAULT '[]',
    run_count   INTEGER NOT NULL DEFAULT 0,
    last_run_at TEXT,
    last_error  TEXT,
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX automations_space_idx ON automations(space_id);

-- ---------- Recordatorios ----------
CREATE TABLE reminders (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id    INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    remind_at  TEXT NOT NULL,
    note       TEXT NOT NULL DEFAULT '',
    sent_at    TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX reminders_pending_idx ON reminders(remind_at) WHERE sent_at IS NULL;

-- Ajustes de cada usuario (canales de notificación: ntfy, Telegram…), como JSON.
CREATE TABLE user_settings (
    user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    data    TEXT NOT NULL DEFAULT '{}'
);

-- ---------- Plantillas ----------
-- kind 'task': una tarea con sus subtareas; kind 'list': estados y tareas de una lista.
CREATE TABLE templates (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    space_id   INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL CHECK (kind IN ('task', 'list')),
    name       TEXT NOT NULL,
    data       TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX templates_space_idx ON templates(space_id);

-- ---------- Paneles ----------
CREATE TABLE dashboards (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    space_id   INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    widgets    TEXT NOT NULL DEFAULT '[]',
    position   REAL NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX dashboards_space_idx ON dashboards(space_id);

CREATE TRIGGER docs_ai AFTER INSERT ON docs BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER docs_au AFTER UPDATE ON docs BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER docs_ad AFTER DELETE ON docs BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER sprints_ai AFTER INSERT ON sprints BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER sprints_au AFTER UPDATE ON sprints BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER sprints_ad AFTER DELETE ON sprints BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER automations_ai AFTER INSERT ON automations BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER automations_au AFTER UPDATE ON automations BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER automations_ad AFTER DELETE ON automations BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER reminders_ai AFTER INSERT ON reminders BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER reminders_au AFTER UPDATE ON reminders BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER reminders_ad AFTER DELETE ON reminders BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER templates_ai AFTER INSERT ON templates BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER templates_ad AFTER DELETE ON templates BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER dashboards_ai AFTER INSERT ON dashboards BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER dashboards_au AFTER UPDATE ON dashboards BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER dashboards_ad AFTER DELETE ON dashboards BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;

-- ---------- Vistas: se añade el tipo "gantt" ----------
-- SQLite no permite cambiar un CHECK: se recrea la tabla conservando los datos.
CREATE TABLE views_new (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    list_id    INTEGER NOT NULL REFERENCES lists(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('list', 'board', 'table', 'calendar', 'gantt')),
    config     TEXT NOT NULL DEFAULT '{}',
    position   REAL NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
INSERT INTO views_new (id, list_id, name, kind, config, position, created_at)
    SELECT id, list_id, name, kind, config, position, created_at FROM views;
DROP TABLE views;
ALTER TABLE views_new RENAME TO views;
CREATE INDEX views_list_idx ON views(list_id);
CREATE TRIGGER views_ai AFTER INSERT ON views BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER views_au AFTER UPDATE ON views BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER views_ad AFTER DELETE ON views BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
