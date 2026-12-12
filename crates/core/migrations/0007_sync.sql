-- Fase 4.3: trabajo sin conexión.

-- Cuándo se cambió por última vez cada campo de cada tarea. Los cambios hechos sin conexión
-- llegan con su hora y solo se aplican si son más recientes (gana el último cambio, campo a campo).
CREATE TABLE task_field_clock (
    task_id INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    field   TEXT NOT NULL,
    at      TEXT NOT NULL,
    PRIMARY KEY (task_id, field)
);

-- Creaciones ya hechas, por clave del cliente: reintentar no duplica.
CREATE TABLE idempotency_keys (
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    key        TEXT NOT NULL,
    kind       TEXT NOT NULL,
    result_id  INTEGER NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (user_id, key)
);
