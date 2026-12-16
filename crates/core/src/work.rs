//! Carpetas, dependencias entre tareas, control de tiempo y vistas guardadas.

use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Value};

use crate::auth::ts;
use crate::db::{required_name, NOW};
use crate::models::*;
use crate::{Db, Error, Result};

const VIEW_KINDS: [&str; 5] = ["list", "board", "table", "calendar", "gantt"];
const MAX_ENTRY_MINUTES: i64 = 7 * 24 * 60;

#[derive(sqlx::FromRow)]
struct ViewRow {
    id: i64,
    list_id: i64,
    name: String,
    kind: String,
    config: String,
    position: f64,
}

impl From<ViewRow> for SavedView {
    fn from(r: ViewRow) -> Self {
        SavedView {
            id: r.id,
            list_id: r.list_id,
            name: r.name,
            kind: r.kind,
            config: serde_json::from_str(&r.config).unwrap_or_else(|_| json!({})),
            position: r.position,
        }
    }
}

fn time_select() -> String {
    format!(
        "SELECT e.id, e.task_id, t.title AS task_title, e.user_id, u.name AS user_name, e.started_at, e.ended_at,
                CAST(ROUND((julianday(COALESCE(e.ended_at, {NOW})) - julianday(e.started_at)) * 86400) AS INTEGER) AS duration,
                e.note, e.via
         FROM time_entries e JOIN tasks t ON t.id = e.task_id JOIN users u ON u.id = e.user_id"
    )
}

fn validate_view_kind(kind: &str) -> Result<String> {
    let k = kind.trim().to_lowercase();
    if VIEW_KINDS.contains(&k.as_str()) {
        Ok(k)
    } else {
        Err(Error::Invalid(format!("tipo de vista desconocido '{kind}' (list, board, table, calendar o gantt)")))
    }
}

impl Db {
    // ---------- Carpetas ----------

    pub(crate) async fn folders_raw(&self, space_id: i64) -> Result<Vec<Folder>> {
        Ok(sqlx::query_as("SELECT * FROM folders WHERE space_id = ? ORDER BY position, id")
            .bind(space_id)
            .fetch_all(&self.pool)
            .await?)
    }

    pub(crate) async fn require_folder(&self, a: &Actor, id: i64) -> Result<Folder> {
        let folder: Folder = sqlx::query_as("SELECT * FROM folders WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("carpeta {id}")))?;
        self.require_space(a, folder.space_id)
            .await
            .map_err(|_| Error::NotFound(format!("carpeta {id}")))?;
        Ok(folder)
    }

    pub async fn create_folder(&self, a: &Actor, new: NewFolder) -> Result<Folder> {
        let name = required_name(&new.name)?;
        self.require_space(a, new.space_id).await?;
        Ok(sqlx::query_as(
            "INSERT INTO folders (space_id, name, position)
             VALUES (?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM folders WHERE space_id = ?))
             RETURNING *",
        )
        .bind(new.space_id)
        .bind(name)
        .bind(new.space_id)
        .fetch_one(&self.pool)
        .await?)
    }

    pub async fn update_folder(&self, a: &Actor, id: i64, patch: FolderPatch) -> Result<Folder> {
        let cur = self.require_folder(a, id).await?;
        let name = match patch.name {
            Some(n) => required_name(&n)?,
            None => cur.name,
        };
        Ok(sqlx::query_as("UPDATE folders SET name = ?, position = ? WHERE id = ? RETURNING *")
            .bind(name)
            .bind(patch.position.unwrap_or(cur.position))
            .bind(id)
            .fetch_one(&self.pool)
            .await?)
    }

    /// Elimina la carpeta con sus listas y tareas.
    pub async fn delete_folder(&self, a: &Actor, id: i64) -> Result<()> {
        self.require_folder(a, id).await?;
        sqlx::query("DELETE FROM folders WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ---------- Dependencias ----------

    pub(crate) async fn dependencies_raw(&self, task_id: i64) -> Result<(Vec<TaskRef>, Vec<TaskRef>)> {
        let select = "SELECT t.id, t.title, t.list_id, s.name AS status_name, s.color AS status_color, s.is_done
                      FROM tasks t JOIN statuses s ON s.id = t.status_id WHERE t.id IN";
        let blocked_by = sqlx::query_as(&format!(
            "{select} (SELECT depends_on FROM task_dependencies WHERE task_id = ?) ORDER BY t.id"
        ))
        .bind(task_id)
        .fetch_all(&self.pool)
        .await?;
        let blocking = sqlx::query_as(&format!(
            "{select} (SELECT task_id FROM task_dependencies WHERE depends_on = ?) ORDER BY t.id"
        ))
        .bind(task_id)
        .fetch_all(&self.pool)
        .await?;
        Ok((blocked_by, blocking))
    }

    /// Pares (tarea, de la que depende) entre tareas de una lista (para el Gantt).
    pub async fn list_dependencies(&self, a: &Actor, list_id: i64) -> Result<Vec<(i64, i64)>> {
        self.get_list(a, list_id).await?;
        Ok(sqlx::query_as(
            "SELECT d.task_id, d.depends_on FROM task_dependencies d
             JOIN tasks t ON t.id = d.task_id WHERE t.list_id = ?",
        )
        .bind(list_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// `task_id` queda bloqueada hasta que se termine `depends_on`.
    pub async fn add_dependency(&self, a: &Actor, task_id: i64, depends_on: i64) -> Result<()> {
        if task_id == depends_on {
            return Err(Error::Invalid("una tarea no puede depender de sí misma".into()));
        }
        let task = self.get_task(a, task_id).await?;
        let other = self.get_task(a, depends_on).await?;
        if task.space_id != other.space_id {
            return Err(Error::Invalid("las dependencias deben estar en el mismo espacio".into()));
        }
        // ¿`depends_on` ya espera (directa o indirectamente) a `task_id`?
        let cycle: i64 = sqlx::query_scalar(
            "WITH RECURSIVE up(id) AS (
                 SELECT depends_on FROM task_dependencies WHERE task_id = ?1
                 UNION
                 SELECT d.depends_on FROM task_dependencies d JOIN up ON d.task_id = up.id
             )
             SELECT COUNT(*) FROM up WHERE id = ?2",
        )
        .bind(depends_on)
        .bind(task_id)
        .fetch_one(&self.pool)
        .await?;
        if cycle > 0 {
            return Err(Error::Invalid(format!(
                "«{}» ya depende de «{}»: se formaría un ciclo",
                other.title, task.title
            )));
        }
        let inserted = sqlx::query("INSERT OR IGNORE INTO task_dependencies (task_id, depends_on) VALUES (?, ?)")
            .bind(task_id)
            .bind(depends_on)
            .execute(&self.pool)
            .await?
            .rows_affected();
        if inserted > 0 {
            self.log_activity(
                a,
                task.space_id,
                Some(task_id),
                &task.title,
                "dependency_added",
                json!({ "depends_on": depends_on, "title": other.title }),
            )
            .await?;
        }
        Ok(())
    }

    pub async fn remove_dependency(&self, a: &Actor, task_id: i64, depends_on: i64) -> Result<()> {
        let task = self.get_task(a, task_id).await?;
        let removed = sqlx::query("DELETE FROM task_dependencies WHERE task_id = ? AND depends_on = ?")
            .bind(task_id)
            .bind(depends_on)
            .execute(&self.pool)
            .await?
            .rows_affected();
        if removed == 0 {
            return Err(Error::NotFound("dependencia".into()));
        }
        let title: String = sqlx::query_scalar("SELECT title FROM tasks WHERE id = ?")
            .bind(depends_on)
            .fetch_optional(&self.pool)
            .await?
            .unwrap_or_default();
        self.log_activity(
            a,
            task.space_id,
            Some(task_id),
            &task.title,
            "dependency_removed",
            json!({ "depends_on": depends_on, "title": title }),
        )
        .await?;
        Ok(())
    }

    // ---------- Tiempo ----------

    pub(crate) async fn time_entries_raw(&self, task_id: i64) -> Result<Vec<TimeEntry>> {
        Ok(sqlx::query_as(&format!("{} WHERE e.task_id = ? ORDER BY e.started_at DESC", time_select()))
            .bind(task_id)
            .fetch_all(&self.pool)
            .await?)
    }

    async fn time_entry(&self, id: i64) -> Result<TimeEntry> {
        sqlx::query_as(&format!("{} WHERE e.id = ?", time_select()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("registro de tiempo {id}")))
    }

    /// Temporizador en marcha del usuario, si lo hay.
    pub async fn running_timer(&self, a: &Actor) -> Result<Option<TimeEntry>> {
        let entry: Option<TimeEntry> =
            sqlx::query_as(&format!("{} WHERE e.user_id = ? AND e.ended_at IS NULL", time_select()))
                .bind(a.user_id)
                .fetch_optional(&self.pool)
                .await?;
        match entry {
            // Si perdió el acceso a la tarea, no se muestra.
            Some(e) if self.get_task(a, e.task_id).await.is_ok() => Ok(Some(e)),
            _ => Ok(None),
        }
    }

    /// Inicia el temporizador en una tarea (detiene el que estuviera en marcha).
    pub async fn start_timer(&self, a: &Actor, task_id: i64) -> Result<TimeEntry> {
        self.start_timer_at(a, task_id, None).await
    }

    /// Como `start_timer`, con la hora en que se pulsó (hecho sin conexión).
    pub async fn start_timer_at(&self, a: &Actor, task_id: i64, at: Option<DateTime<Utc>>) -> Result<TimeEntry> {
        self.get_task(a, task_id).await?;
        let at = client_now(at);
        // Solo hay un temporizador por usuario: al iniciar otro se para el que estuviera en marcha.
        sqlx::query("UPDATE time_entries SET ended_at = MAX(started_at, ?) WHERE user_id = ? AND ended_at IS NULL")
            .bind(ts(at))
            .bind(a.user_id)
            .execute(&self.pool)
            .await?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO time_entries (task_id, user_id, started_at, via) VALUES (?, ?, ?, ?) RETURNING id",
        )
        .bind(task_id)
        .bind(a.user_id)
        .bind(ts(at))
        .bind(&a.via)
        .fetch_one(&self.pool)
        .await?;
        self.time_entry(id).await
    }

    /// Detiene el temporizador en marcha y devuelve el registro, si había uno.
    pub async fn stop_timer(&self, a: &Actor) -> Result<Option<TimeEntry>> {
        self.stop_timer_at(a, None).await
    }

    /// Como `stop_timer`, con la hora en que se pulsó (nunca antes de que empezara).
    pub async fn stop_timer_at(&self, a: &Actor, at: Option<DateTime<Utc>>) -> Result<Option<TimeEntry>> {
        let at = client_now(at);
        let ws_only = a.workspace_space_sql("l.space_id");
        let id: Option<i64> = sqlx::query_scalar(&format!(
            "SELECT e.id FROM time_entries e JOIN tasks t ON t.id = e.task_id JOIN lists l ON l.id = t.list_id
             WHERE e.user_id = ? AND e.ended_at IS NULL{ws_only} ORDER BY e.id LIMIT 1"
        ))
        .bind(a.user_id)
        .fetch_optional(&self.pool)
        .await?;
        let Some(id) = id else { return Ok(None) };
        sqlx::query("UPDATE time_entries SET ended_at = MAX(started_at, ?) WHERE id = ?")
            .bind(ts(at))
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(Some(self.time_entry(id).await?))
    }

    /// Registro manual (p. ej. "45 minutos ayer").
    pub async fn add_time_entry(&self, a: &Actor, task_id: i64, new: NewTimeEntry) -> Result<TimeEntry> {
        self.add_time_entry_at(a, task_id, new, None).await
    }

    /// Como `add_time_entry`; sin inicio, termina en `at` (la hora del cliente) en vez de ahora.
    pub async fn add_time_entry_at(&self, a: &Actor, task_id: i64, new: NewTimeEntry, at: Option<DateTime<Utc>>) -> Result<TimeEntry> {
        self.get_task(a, task_id).await?;
        if !(1..=MAX_ENTRY_MINUTES).contains(&new.minutes) {
            return Err(Error::Invalid("la duración debe estar entre 1 minuto y 7 días".into()));
        }
        let duration = Duration::minutes(new.minutes);
        let start: DateTime<Utc> = match new.started_at.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => DateTime::parse_from_rfc3339(s)
                .map(|d| d.with_timezone(&Utc))
                .map_err(|_| Error::Invalid(format!("fecha de inicio inválida '{s}' (ISO 8601)")))?,
            None => client_now(at) - duration,
        };
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO time_entries (task_id, user_id, started_at, ended_at, note, via)
             VALUES (?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(task_id)
        .bind(a.user_id)
        .bind(ts(start))
        .bind(ts(start + duration))
        .bind(new.note.trim())
        .bind(&a.via)
        .fetch_one(&self.pool)
        .await?;
        self.time_entry(id).await
    }

    /// Cada usuario solo borra sus propios registros (de tareas accesibles en su workspace).
    pub async fn delete_time_entry(&self, a: &Actor, id: i64) -> Result<()> {
        let task_id: Option<i64> = sqlx::query_scalar("SELECT task_id FROM time_entries WHERE id = ? AND user_id = ?")
            .bind(id)
            .bind(a.user_id)
            .fetch_optional(&self.pool)
            .await?;
        let task_id = task_id.ok_or_else(|| Error::NotFound(format!("registro de tiempo {id}")))?;
        self.get_task(a, task_id).await.map_err(|_| Error::NotFound(format!("registro de tiempo {id}")))?;
        let res = sqlx::query("DELETE FROM time_entries WHERE id = ? AND user_id = ?")
            .bind(id)
            .bind(a.user_id)
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound(format!("registro de tiempo {id}")));
        }
        Ok(())
    }

    // ---------- Vistas guardadas ----------

    pub async fn list_views(&self, a: &Actor, list_id: i64) -> Result<Vec<SavedView>> {
        self.get_list(a, list_id).await?;
        let rows: Vec<ViewRow> = sqlx::query_as(
            "SELECT id, list_id, name, kind, config, position FROM views WHERE list_id = ? ORDER BY position, id",
        )
        .bind(list_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(SavedView::from).collect())
    }

    async fn require_view(&self, a: &Actor, id: i64) -> Result<SavedView> {
        let row: ViewRow =
            sqlx::query_as("SELECT id, list_id, name, kind, config, position FROM views WHERE id = ?")
                .bind(id)
                .fetch_optional(&self.pool)
                .await?
                .ok_or_else(|| Error::NotFound(format!("vista {id}")))?;
        self.get_list(a, row.list_id)
            .await
            .map_err(|_| Error::NotFound(format!("vista {id}")))?;
        Ok(row.into())
    }

    pub async fn create_view(&self, a: &Actor, list_id: i64, new: NewView) -> Result<SavedView> {
        self.get_list(a, list_id).await?;
        let name = required_name(&new.name)?;
        let kind = validate_view_kind(&new.kind)?;
        let config = if new.config.is_null() { json!({}) } else { new.config };
        let row: ViewRow = sqlx::query_as(
            "INSERT INTO views (list_id, name, kind, config, position)
             VALUES (?, ?, ?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM views WHERE list_id = ?))
             RETURNING id, list_id, name, kind, config, position",
        )
        .bind(list_id)
        .bind(name)
        .bind(kind)
        .bind(config.to_string())
        .bind(list_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(row.into())
    }

    pub async fn update_view(&self, a: &Actor, id: i64, patch: ViewPatch) -> Result<SavedView> {
        let cur = self.require_view(a, id).await?;
        let name = match patch.name {
            Some(n) => required_name(&n)?,
            None => cur.name,
        };
        let kind = match patch.kind {
            Some(k) => validate_view_kind(&k)?,
            None => cur.kind,
        };
        let config: Value = patch.config.unwrap_or(cur.config);
        let row: ViewRow = sqlx::query_as(
            "UPDATE views SET name = ?, kind = ?, config = ?, position = ? WHERE id = ?
             RETURNING id, list_id, name, kind, config, position",
        )
        .bind(name)
        .bind(kind)
        .bind(config.to_string())
        .bind(patch.position.unwrap_or(cur.position))
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        Ok(row.into())
    }

    pub async fn delete_view(&self, a: &Actor, id: i64) -> Result<()> {
        self.require_view(a, id).await?;
        sqlx::query("DELETE FROM views WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}

/// Hora de un cambio hecho sin conexión: la del cliente, pero nunca en el futuro ni más de 30 días
/// atrás (un reloj mal puesto no debe crear registros absurdos).
fn client_now(at: Option<DateTime<Utc>>) -> DateTime<Utc> {
    let now = Utc::now();
    match at {
        Some(t) if t <= now && t > now - Duration::days(30) => t,
        _ => now,
    }
}

