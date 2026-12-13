-- Automatizaciones por fecha y hora («cuando llega la fecha límite», «cada lunes a las 8:00»):
-- lo ya ejecutado, para no repetirlo (ni tras reiniciar el servidor).
CREATE TABLE automation_runs (
    automation_id INTEGER NOT NULL REFERENCES automations(id) ON DELETE CASCADE,
    key           TEXT NOT NULL,
    at            TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    PRIMARY KEY (automation_id, key)
);
-- Quién la creó: en nombre de quién actúan las que no las dispara nadie.
ALTER TABLE automations ADD COLUMN created_by INTEGER REFERENCES users(id) ON DELETE SET NULL;

-- Recordatorios relativos al vencimiento: N días antes (0 = el mismo día) a una hora (HH:MM).
-- Se recalculan si cambia la fecha límite y se rearman cuando la tarea se repite.
ALTER TABLE reminders ADD COLUMN before_days INTEGER;
ALTER TABLE reminders ADD COLUMN at_time TEXT;
