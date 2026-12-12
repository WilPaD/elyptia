-- Fase 2: carpetas, responsables, fechas de inicio, recurrencia, dependencias,
-- campos personalizados, control de tiempo, actividad, notificaciones y vistas guardadas.

-- Carpetas: espacio → carpeta → lista (las listas pueden seguir directamente en el espacio).
CREATE TABLE folders (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    space_id   INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    position   REAL NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX folders_space_idx ON folders(space_id);
ALTER TABLE lists ADD COLUMN folder_id INTEGER REFERENCES folders(id) ON DELETE CASCADE;

-- Fechas y recurrencia. `recurrence` es JSON: {"freq":"weekly","interval":1}
ALTER TABLE tasks ADD COLUMN start_date TEXT;
ALTER TABLE tasks ADD COLUMN recurrence TEXT;

-- Responsables (miembros del espacio de la tarea).
CREATE TABLE task_assignees (
    task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, user_id)
);
CREATE INDEX task_assignees_user_idx ON task_assignees(user_id);

-- Dependencias: `task_id` está bloqueada por `depends_on` (que debe terminarse antes).
CREATE TABLE task_dependencies (
    task_id    INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    depends_on INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, depends_on),
    CHECK (task_id <> depends_on)
);
CREATE INDEX task_dependencies_rev_idx ON task_dependencies(depends_on);

-- Campos personalizados, definidos por espacio (los usan todas sus listas).
-- `options` (JSON) son las opciones de un campo de selección: [{"id","name","color"}].
CREATE TABLE custom_fields (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    space_id   INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('text', 'number', 'date', 'select', 'checkbox', 'url', 'person', 'relation')),
    options    TEXT NOT NULL DEFAULT '[]',
    position   REAL NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX custom_fields_space_idx ON custom_fields(space_id);

-- Valor de un campo en una tarea, como JSON (texto, número, "AAAA-MM-DD", id de opción,
-- booleano, id de usuario o lista de ids de tareas).
CREATE TABLE task_field_values (
    task_id  INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    field_id INTEGER NOT NULL REFERENCES custom_fields(id) ON DELETE CASCADE,
    value    TEXT NOT NULL,
    PRIMARY KEY (task_id, field_id)
);

-- Control de tiempo. Un registro sin `ended_at` es un temporizador en marcha (uno por usuario).
CREATE TABLE time_entries (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id    INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    started_at TEXT NOT NULL,
    ended_at   TEXT,
    note       TEXT NOT NULL DEFAULT '',
    via        TEXT,
    CHECK (ended_at IS NULL OR ended_at >= started_at)
);
CREATE INDEX time_entries_task_idx ON time_entries(task_id);
CREATE UNIQUE INDEX time_entries_running_idx ON time_entries(user_id) WHERE ended_at IS NULL;

-- Registro de actividad. Conserva el título por si la tarea se borra.
CREATE TABLE activity (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    space_id   INTEGER NOT NULL REFERENCES spaces(id) ON DELETE CASCADE,
    task_id    INTEGER REFERENCES tasks(id) ON DELETE SET NULL,
    task_title TEXT NOT NULL DEFAULT '',
    user_id    INTEGER REFERENCES users(id) ON DELETE SET NULL,
    via        TEXT,
    kind       TEXT NOT NULL,
    data       TEXT NOT NULL DEFAULT '{}',
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX activity_task_idx ON activity(task_id);
CREATE INDEX activity_space_idx ON activity(space_id, id);

-- Bandeja de entrada: actividad que le interesa a cada usuario.
CREATE TABLE notifications (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id     INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    activity_id INTEGER NOT NULL REFERENCES activity(id) ON DELETE CASCADE,
    read_at     TEXT,
    UNIQUE (user_id, activity_id)
);
CREATE INDEX notifications_user_idx ON notifications(user_id, read_at);

-- Vistas guardadas de una lista: tipo (lista, tablero, tabla, calendario) y configuración
-- (filtros, orden, agrupación, columnas) como JSON que interpreta la interfaz.
CREATE TABLE views (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    list_id    INTEGER NOT NULL REFERENCES lists(id) ON DELETE CASCADE,
    name       TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('list', 'board', 'table', 'calendar')),
    config     TEXT NOT NULL DEFAULT '{}',
    position   REAL NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
CREATE INDEX views_list_idx ON views(list_id);

CREATE TRIGGER folders_ai AFTER INSERT ON folders BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER folders_au AFTER UPDATE ON folders BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER folders_ad AFTER DELETE ON folders BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER task_assignees_ai AFTER INSERT ON task_assignees BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER task_assignees_ad AFTER DELETE ON task_assignees BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER task_dependencies_ai AFTER INSERT ON task_dependencies BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER task_dependencies_ad AFTER DELETE ON task_dependencies BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER custom_fields_ai AFTER INSERT ON custom_fields BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER custom_fields_au AFTER UPDATE ON custom_fields BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER custom_fields_ad AFTER DELETE ON custom_fields BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER task_field_values_ai AFTER INSERT ON task_field_values BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER task_field_values_au AFTER UPDATE ON task_field_values BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER task_field_values_ad AFTER DELETE ON task_field_values BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER time_entries_ai AFTER INSERT ON time_entries BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER time_entries_au AFTER UPDATE ON time_entries BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER time_entries_ad AFTER DELETE ON time_entries BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER notifications_ai AFTER INSERT ON notifications BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER notifications_au AFTER UPDATE ON notifications BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER views_ai AFTER INSERT ON views BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER views_au AFTER UPDATE ON views BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
CREATE TRIGGER views_ad AFTER DELETE ON views BEGIN UPDATE meta SET rev = rev + 1 WHERE id = 1; END;
