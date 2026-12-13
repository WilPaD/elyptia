-- Trabajo sin conexión, todo: cualquier creación hecha sin conexión lleva una clave; el primer
-- envío guarda su respuesta y un reintento recibe la misma, sin repetir la operación.
CREATE TABLE idempotent_responses (
    user_id    INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    key        TEXT NOT NULL,
    status     INTEGER NOT NULL,
    body       BLOB NOT NULL,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (user_id, key)
);

-- Época del estado Yjs de cada doc: cambia cuando el estado se rehace desde cero (doc nuevo o
-- anterior a la colaboración). Los dispositivos guardan su copia del doc por época: si cambia,
-- descartan la suya en lugar de mezclar dos historias distintas (duplicaría el texto).
ALTER TABLE docs ADD COLUMN yepoch TEXT;
