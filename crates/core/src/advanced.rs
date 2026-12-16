//! Docs, sprints, recordatorios, ajustes de usuario, plantillas, paneles y estadísticas.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use serde_json::{json, Value};

use crate::auth::ts;
use yrs::{ReadTxn, Transact};
use crate::db::{required_name, NOW};
use crate::markdown;
use crate::models::*;
use crate::{Db, Error, Result};

const MAX_DOC_BYTES: usize = 2 * 1024 * 1024;

fn parse_day(s: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").map_err(|_| Error::Invalid(format!("fecha inválida '{s}', usa AAAA-MM-DD")))
}

#[derive(sqlx::FromRow)]
struct DocRow {
    id: i64,
    space_id: i64,
    parent_id: Option<i64>,
    list_id: Option<i64>,
    title: String,
    content: String,
    position: f64,
    created_at: String,
    updated_at: String,
    created_by_name: Option<String>,
    updated_by_name: Option<String>,
    created_via: Option<String>,
    updated_via: Option<String>,
}

const DOC_SELECT: &str = "SELECT d.id, d.space_id, d.parent_id, d.list_id, d.title, d.content, d.position, d.created_at, d.updated_at,
       cu.name AS created_by_name, uu.name AS updated_by_name, d.created_via, d.updated_via
FROM docs d LEFT JOIN users cu ON cu.id = d.created_by LEFT JOIN users uu ON uu.id = d.updated_by";

impl DocRow {
    fn summary(&self) -> DocSummary {
        DocSummary {
            id: self.id,
            space_id: self.space_id,
            parent_id: self.parent_id,
            list_id: self.list_id,
            title: self.title.clone(),
            position: self.position,
            updated_at: self.updated_at.clone(),
            updated_by_name: self.updated_by_name.clone(),
            updated_via: self.updated_via.clone(),
        }
    }
}

impl Db {
    // =================================================================
    // Docs
    // =================================================================

    /// Docs del espacio (o de todos los del usuario), opcionalmente buscando en título y texto.
    pub async fn list_docs(&self, a: &Actor, space_id: Option<i64>, q: Option<&str>) -> Result<Vec<DocSummary>> {
        if let Some(s) = space_id {
            self.require_space(a, s).await?;
        }
        let pattern = q.map(str::trim).filter(|q| !q.is_empty()).map(|q| format!("%{q}%"));
        let rows: Vec<DocRow> = sqlx::query_as(&format!(
            "{DOC_SELECT} WHERE d.space_id IN (SELECT space_id FROM effective_space_members WHERE user_id = ?1){}
               AND (?2 IS NULL OR d.space_id = ?2)
               AND (?3 IS NULL OR d.title LIKE ?3 OR d.content_text LIKE ?3)
             ORDER BY d.position, d.id",
            format!("{}{}", a.scope.space_sql("d.space_id"), a.workspace_space_sql("d.space_id"))
        ))
        .bind(a.user_id)
        .bind(space_id)
        .bind(pattern)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.iter().map(DocRow::summary).collect())
    }

    async fn doc_row(&self, a: &Actor, id: i64) -> Result<DocRow> {
        let row: DocRow = sqlx::query_as(&format!("{DOC_SELECT} WHERE d.id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("doc {id}")))?;
        self.require_space(a, row.space_id)
            .await
            .map_err(|_| Error::NotFound(format!("doc {id}")))?;
        Ok(row)
    }

    pub async fn get_doc(&self, a: &Actor, id: i64) -> Result<Doc> {
        let row = self.doc_row(a, id).await?;
        let content: Value = serde_json::from_str(&row.content).unwrap_or_else(|_| markdown::empty_doc());
        let mentions = sqlx::query_as(
            "SELECT t.id, t.title, t.list_id, s.name AS status_name, s.color AS status_color, s.is_done
             FROM doc_mentions m JOIN tasks t ON t.id = m.task_id JOIN statuses s ON s.id = t.status_id
             WHERE m.doc_id = ? ORDER BY t.id",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        Ok(Doc {
            summary: row.summary(),
            markdown: markdown::to_markdown(&content),
            content,
            created_at: row.created_at,
            created_by_name: row.created_by_name,
            created_via: row.created_via,
            mentions,
        })
    }

    fn check_content(content: &Value) -> Result<String> {
        if !markdown::is_doc(content) {
            return Err(Error::Invalid("el contenido debe ser un documento del editor ({\"type\":\"doc\"})".into()));
        }
        let s = content.to_string();
        if s.len() > MAX_DOC_BYTES {
            return Err(Error::Invalid("el doc es demasiado grande (máx. 2 MB)".into()));
        }
        Ok(s)
    }

    /// Guarda texto plano y menciones (solo tareas del mismo espacio).
    pub(crate) async fn index_doc_pub(&self, doc_id: i64, space_id: i64, content: &Value) -> Result<()> {
        self.index_doc(doc_id, space_id, content).await
    }

    async fn index_doc(&self, doc_id: i64, space_id: i64, content: &Value) -> Result<()> {
        sqlx::query("UPDATE docs SET content_text = ? WHERE id = ?")
            .bind(markdown::plain_text(content))
            .bind(doc_id)
            .execute(&self.pool)
            .await?;
        sqlx::query("DELETE FROM doc_mentions WHERE doc_id = ?")
            .bind(doc_id)
            .execute(&self.pool)
            .await?;
        for task_id in markdown::mentions(content) {
            sqlx::query(
                "INSERT OR IGNORE INTO doc_mentions (doc_id, task_id)
                 SELECT ?, t.id FROM tasks t JOIN lists l ON l.id = t.list_id WHERE t.id = ? AND l.space_id = ?",
            )
            .bind(doc_id)
            .bind(task_id)
            .bind(space_id)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    /// Comprueba dónde va un doc: su doc padre y su lista deben ser del espacio, sin ciclos, y una
    /// subpágina no está en ninguna lista (va con su doc).
    async fn check_doc_place(&self, space_id: i64, id: Option<i64>, parent_id: Option<i64>, list_id: Option<i64>) -> Result<(Option<i64>, Option<i64>)> {
        if let Some(p) = parent_id {
            let parent_space: Option<i64> = sqlx::query_scalar("SELECT space_id FROM docs WHERE id = ?").bind(p).fetch_optional(&self.pool).await?;
            if parent_space != Some(space_id) {
                return Err(Error::Invalid("el doc padre no es de este espacio".into()));
            }
            // Sin ciclos: el padre no puede ser el propio doc ni una de sus subpáginas.
            if let Some(id) = id {
                let mut cur = Some(p);
                while let Some(c) = cur {
                    if c == id {
                        return Err(Error::Invalid("un doc no puede ir dentro de sí mismo ni de sus subpáginas".into()));
                    }
                    cur = sqlx::query_scalar("SELECT parent_id FROM docs WHERE id = ?").bind(c).fetch_optional(&self.pool).await?.flatten();
                }
            }
            return Ok((Some(p), None));
        }
        if let Some(l) = list_id {
            let list_space: Option<i64> = sqlx::query_scalar("SELECT space_id FROM lists WHERE id = ?").bind(l).fetch_optional(&self.pool).await?;
            if list_space != Some(space_id) {
                return Err(Error::Invalid("la lista no es de este espacio".into()));
            }
        }
        Ok((None, list_id))
    }

    pub async fn create_doc(&self, a: &Actor, new: NewDoc) -> Result<Doc> {
        self.require_space(a, new.space_id).await?;
        let title = required_name(&new.title)?;
        let (parent_id, list_id) = self.check_doc_place(new.space_id, None, new.parent_id, new.list_id).await?;
        let ydoc = match &new.ystate {
            Some(b64) => Some(crate::collab::doc_from_state_b64(b64)?),
            None => None,
        };
        let content = match (&ydoc, new.content, new.markdown) {
            (Some(d), _, _) => crate::collab::doc_json(d),
            (None, Some(c), _) => c,
            (None, None, Some(md)) => markdown::from_markdown(&md),
            (None, None, None) => markdown::empty_doc(),
        };
        let raw = Self::check_content(&content)?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO docs (space_id, title, content, position, created_by, updated_by, created_via, updated_via, parent_id, list_id)
             VALUES (?, ?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM docs WHERE space_id = ?), ?, ?, ?, ?, ?, ?)
             RETURNING id",
        )
        .bind(new.space_id)
        .bind(title)
        .bind(raw)
        .bind(new.space_id)
        .bind(a.user_id)
        .bind(a.user_id)
        .bind(&a.via)
        .bind(&a.via)
        .bind(parent_id)
        .bind(list_id)
        .fetch_one(&self.pool)
        .await?;
        let ydoc = ydoc.unwrap_or_else(|| crate::collab::doc_from_json(&content));
        let state = ydoc.transact().encode_state_as_update_v1(&yrs::StateVector::default());
        sqlx::query("UPDATE docs SET ydoc = ?, yepoch = ? WHERE id = ?")
            .bind(state)
            .bind(crate::auth::random_secret(8))
            .bind(id)
            .execute(&self.pool)
            .await?;
        self.index_doc(id, new.space_id, &content).await?;
        self.get_doc(a, id).await
    }

    pub async fn update_doc(&self, a: &Actor, id: i64, patch: DocPatch) -> Result<Doc> {
        let row = self.doc_row(a, id).await?;
        let title = match patch.title {
            Some(t) => required_name(&t)?,
            None => row.title.clone(),
        };
        // El contenido pasa por el documento Yjs (que puede tener cambios de un editor abierto) y
        // se recalcula desde él: así API, MCP y editores ven lo mismo.
        let change = match (patch.content, patch.markdown, patch.append_markdown) {
            (Some(c), _, _) => Some((c, false)),
            (None, Some(md), _) => Some((markdown::from_markdown(&md), false)),
            (None, None, Some(md)) => Some((markdown::from_markdown(&md), true)),
            _ => None,
        };
        let content = match change {
            Some((c, append)) => {
                Self::check_content(&c)?;
                self.set_doc_content(id, &c, append.then_some(&c)).await?;
                let full = self.live_doc_raw(id).await?.to_json();
                Some(full)
            }
            None => None,
        };
        let raw = match &content {
            Some(c) => Self::check_content(c)?,
            None => row.content.clone(),
        };
        // Dónde va: indicar el padre o la lista lo mueve (un padre lo saca de su lista).
        let place = match (patch.parent_id, patch.list_id) {
            (None, None) => (row.parent_id, row.list_id),
            (Some(p), l) => self.check_doc_place(row.space_id, Some(id), p, l.flatten()).await?,
            (None, Some(l)) => self.check_doc_place(row.space_id, Some(id), None, l).await?,
        };
        sqlx::query(&format!(
            "UPDATE docs SET title = ?, content = ?, position = ?, updated_by = ?, updated_via = ?, updated_at = {NOW},
                 parent_id = ?, list_id = ?
             WHERE id = ?"
        ))
        .bind(title)
        .bind(raw)
        .bind(patch.position.unwrap_or(row.position))
        .bind(a.user_id)
        .bind(&a.via)
        .bind(place.0)
        .bind(place.1)
        .bind(id)
        .execute(&self.pool)
        .await?;
        if let Some(c) = content {
            self.index_doc(id, row.space_id, &c).await?;
        }
        self.get_doc(a, id).await
    }

    pub async fn delete_doc(&self, a: &Actor, id: i64) -> Result<()> {
        self.doc_row(a, id).await?;
        sqlx::query("DELETE FROM docs WHERE id = ?").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    // =================================================================
    // Sprints
    // =================================================================

    pub async fn list_sprints(&self, a: &Actor, space_id: i64) -> Result<Vec<Sprint>> {
        self.require_space(a, space_id).await?;
        Ok(sqlx::query_as("SELECT id, space_id, name, start_date, end_date, goal FROM sprints WHERE space_id = ? ORDER BY start_date, id")
            .bind(space_id)
            .fetch_all(&self.pool)
            .await?)
    }

    async fn require_sprint(&self, a: &Actor, id: i64) -> Result<Sprint> {
        let s: Sprint = sqlx::query_as("SELECT id, space_id, name, start_date, end_date, goal FROM sprints WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("sprint {id}")))?;
        self.require_space(a, s.space_id)
            .await
            .map_err(|_| Error::NotFound(format!("sprint {id}")))?;
        Ok(s)
    }

    /// El sprint debe ser del espacio de la tarea.
    pub(crate) async fn check_sprint(&self, sprint_id: i64, space_id: i64) -> Result<()> {
        let s: Option<i64> = sqlx::query_scalar("SELECT space_id FROM sprints WHERE id = ?")
            .bind(sprint_id)
            .fetch_optional(&self.pool)
            .await?;
        match s {
            Some(sid) if sid == space_id => Ok(()),
            Some(_) => Err(Error::Invalid("el sprint es de otro espacio".into())),
            None => Err(Error::Invalid(format!("no existe el sprint {sprint_id}"))),
        }
    }

    /// Sprint en curso (hoy entre sus fechas) del espacio.
    pub async fn current_sprint(&self, a: &Actor, space_id: i64) -> Result<Option<Sprint>> {
        let today = crate::today().format("%Y-%m-%d").to_string();
        Ok(self
            .list_sprints(a, space_id)
            .await?
            .into_iter()
            .find(|s| s.start_date <= today && today <= s.end_date))
    }

    pub async fn create_sprint(&self, a: &Actor, space_id: i64, new: NewSprint) -> Result<Sprint> {
        self.require_space(a, space_id).await?;
        let name = required_name(&new.name)?;
        let (start, end) = (parse_day(&new.start_date)?, parse_day(&new.end_date)?);
        if end < start {
            return Err(Error::Invalid("el sprint no puede terminar antes de empezar".into()));
        }
        Ok(sqlx::query_as(
            "INSERT INTO sprints (space_id, name, start_date, end_date, goal) VALUES (?, ?, ?, ?, ?)
             RETURNING id, space_id, name, start_date, end_date, goal",
        )
        .bind(space_id)
        .bind(name)
        .bind(start.to_string())
        .bind(end.to_string())
        .bind(new.goal.trim())
        .fetch_one(&self.pool)
        .await?)
    }

    pub async fn update_sprint(&self, a: &Actor, id: i64, patch: SprintPatch) -> Result<Sprint> {
        let cur = self.require_sprint(a, id).await?;
        let name = match patch.name {
            Some(n) => required_name(&n)?,
            None => cur.name,
        };
        let start = parse_day(patch.start_date.as_deref().unwrap_or(&cur.start_date))?;
        let end = parse_day(patch.end_date.as_deref().unwrap_or(&cur.end_date))?;
        if end < start {
            return Err(Error::Invalid("el sprint no puede terminar antes de empezar".into()));
        }
        Ok(sqlx::query_as(
            "UPDATE sprints SET name = ?, start_date = ?, end_date = ?, goal = ? WHERE id = ?
             RETURNING id, space_id, name, start_date, end_date, goal",
        )
        .bind(name)
        .bind(start.to_string())
        .bind(end.to_string())
        .bind(patch.goal.map(|g| g.trim().to_string()).unwrap_or(cur.goal))
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    pub async fn delete_sprint(&self, a: &Actor, id: i64) -> Result<()> {
        self.require_sprint(a, id).await?;
        sqlx::query("DELETE FROM sprints WHERE id = ?").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// Progreso y burndown. Si las tareas tienen puntos se cuentan puntos; si no, tareas.
    pub async fn sprint_report(&self, a: &Actor, id: i64) -> Result<SprintReport> {
        let sprint = self.require_sprint(a, id).await?;
        let rows: Vec<(Option<f64>, Option<String>)> = sqlx::query_as(
            "SELECT t.points, t.completed_at FROM tasks t WHERE t.sprint_id = ?",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        let use_points = rows.iter().any(|(p, _)| p.unwrap_or(0.0) > 0.0);
        let weight = |p: Option<f64>| if use_points { p.unwrap_or(0.0) } else { 1.0 };
        let total: f64 = rows.iter().map(|(p, _)| weight(*p)).sum();
        let done: f64 = rows.iter().filter(|(_, c)| c.is_some()).map(|(p, _)| weight(*p)).sum();

        let start = parse_day(&sprint.start_date)?;
        let end = parse_day(&sprint.end_date)?;
        let today = crate::today();
        let days = (end - start).num_days().max(0) + 1;
        let mut burndown = Vec::with_capacity(days as usize);
        for i in 0..days {
            let d = start + Duration::days(i);
            let day = d.format("%Y-%m-%d").to_string();
            // Lo completado antes del sprint cuenta como hecho desde el primer día.
            let done_by: f64 = rows
                .iter()
                .filter(|(_, c)| c.as_deref().is_some_and(|c| crate::local_day(c) <= day))
                .map(|(p, _)| weight(*p))
                .sum();
            let ideal = if days > 1 { total * (1.0 - i as f64 / (days - 1) as f64) } else { 0.0 };
            burndown.push(BurnPoint {
                date: day,
                remaining: (d <= today).then_some(total - done_by),
                ideal: (ideal * 100.0).round() / 100.0,
            });
        }
        Ok(SprintReport {
            unit: if use_points { "points" } else { "tasks" }.into(),
            total,
            done,
            total_tasks: rows.len() as i64,
            done_tasks: rows.iter().filter(|(_, c)| c.is_some()).count() as i64,
            burndown,
            sprint,
        })
    }

    // =================================================================
    // Recordatorios y ajustes de notificación
    // =================================================================

    pub(crate) async fn task_reminders_raw(&self, task_id: i64, user_id: i64) -> Result<Vec<Reminder>> {
        Ok(sqlx::query_as(
            "SELECT r.id, r.task_id, t.title AS task_title, r.user_id, r.remind_at, r.note, r.sent_at, r.before_days, r.at_time
             FROM reminders r JOIN tasks t ON t.id = r.task_id
             WHERE r.task_id = ? AND r.user_id = ? AND r.sent_at IS NULL ORDER BY r.remind_at",
        )
        .bind(task_id)
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn add_reminder(&self, a: &Actor, task_id: i64, new: NewReminder) -> Result<Reminder> {
        let task = self.get_task(a, task_id).await?;
        let (at, before_days, at_time) = match new.before_days {
            Some(days) => {
                let days = days.clamp(0, 365);
                let time = parse_hhmm(new.at_time.as_deref().unwrap_or("09:00"))?;
                let due = task.due_date.as_deref().ok_or_else(|| Error::Invalid("la tarea no tiene fecha límite".into()))?;
                let at = relative_moment(due, days, &time).ok_or_else(|| Error::Invalid("fecha límite no válida".into()))?;
                (at, Some(days), Some(time))
            }
            None => {
                let at = DateTime::parse_from_rfc3339(new.remind_at.trim())
                    .map_err(|_| Error::Invalid(format!("fecha inválida '{}' (ISO 8601 con zona horaria)", new.remind_at)))?
                    .with_timezone(&Utc);
                (at, None, None)
            }
        };
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO reminders (task_id, user_id, remind_at, note, before_days, at_time) VALUES (?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(task_id)
        .bind(a.user_id)
        .bind(ts(at))
        .bind(new.note.trim())
        .bind(before_days)
        .bind(&at_time)
        .fetch_one(&self.pool)
        .await?;
        Ok(sqlx::query_as(
            "SELECT r.id, r.task_id, t.title AS task_title, r.user_id, r.remind_at, r.note, r.sent_at, r.before_days, r.at_time
             FROM reminders r JOIN tasks t ON t.id = r.task_id WHERE r.id = ?",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Cada usuario borra solo sus recordatorios (de una tarea accesible en su workspace).
    pub async fn delete_reminder(&self, a: &Actor, id: i64) -> Result<()> {
        let task_id: Option<i64> = sqlx::query_scalar("SELECT task_id FROM reminders WHERE id = ? AND user_id = ?")
            .bind(id)
            .bind(a.user_id)
            .fetch_optional(&self.pool)
            .await?;
        let task_id = task_id.ok_or_else(|| Error::NotFound(format!("recordatorio {id}")))?;
        self.get_task(a, task_id).await.map_err(|_| Error::NotFound(format!("recordatorio {id}")))?;
        let n = sqlx::query("DELETE FROM reminders WHERE id = ? AND user_id = ?")
            .bind(id)
            .bind(a.user_id)
            .execute(&self.pool)
            .await?
            .rows_affected();
        if n == 0 {
            return Err(Error::NotFound(format!("recordatorio {id}")));
        }
        Ok(())
    }

    /// Recordatorios vencidos sin enviar. Los marca como enviados, crea la notificación en la
    /// bandeja de su usuario y los devuelve para que el servidor los mande por otros canales.
    /// Recalcula los recordatorios relativos de una tarea tras cambiar su fecha límite: sin fecha
    /// se borran; los ya enviados se rearman si su nueva hora es futura (tareas que se repiten).
    pub(crate) async fn rearm_relative_reminders(&self, task_id: i64, due: Option<&str>) -> Result<()> {
        let rows: Vec<(i64, i64, Option<String>)> =
            sqlx::query_as("SELECT id, before_days, at_time FROM reminders WHERE task_id = ? AND before_days IS NOT NULL")
                .bind(task_id)
                .fetch_all(&self.pool)
                .await?;
        for (id, days, time) in rows {
            let at = due.and_then(|d| relative_moment(d, days, time.as_deref().unwrap_or("09:00")));
            match at {
                None => {
                    sqlx::query("DELETE FROM reminders WHERE id = ?").bind(id).execute(&self.pool).await?;
                }
                Some(at) => {
                    sqlx::query("UPDATE reminders SET remind_at = ?, sent_at = CASE WHEN ? > ? THEN NULL ELSE sent_at END WHERE id = ?")
                        .bind(ts(at))
                        .bind(ts(at))
                        .bind(ts(Utc::now()))
                        .bind(id)
                        .execute(&self.pool)
                        .await?;
                }
            }
        }
        Ok(())
    }

    /// Copia los recordatorios relativos de una tarea a otra (la siguiente de una que se repite).
    pub(crate) async fn copy_relative_reminders(&self, from: i64, to: i64, due: Option<&str>) -> Result<()> {
        let Some(due) = due else { return Ok(()) };
        let rows: Vec<(i64, String, i64, Option<String>)> =
            sqlx::query_as("SELECT user_id, note, before_days, at_time FROM reminders WHERE task_id = ? AND before_days IS NOT NULL")
                .bind(from)
                .fetch_all(&self.pool)
                .await?;
        for (user, note, days, time) in rows {
            let time = time.unwrap_or_else(|| "09:00".into());
            let Some(at) = relative_moment(due, days, &time) else { continue };
            sqlx::query("INSERT INTO reminders (task_id, user_id, remind_at, note, before_days, at_time) VALUES (?, ?, ?, ?, ?, ?)")
                .bind(to)
                .bind(user)
                .bind(ts(at))
                .bind(note)
                .bind(days)
                .bind(time)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }

    pub async fn fire_due_reminders(&self) -> Result<Vec<Reminder>> {
        let now = ts(Utc::now());
        let due: Vec<Reminder> = sqlx::query_as(
            "SELECT r.id, r.task_id, t.title AS task_title, r.user_id, r.remind_at, r.note, r.sent_at, r.before_days, r.at_time
             FROM reminders r JOIN tasks t ON t.id = r.task_id
             WHERE r.sent_at IS NULL AND r.remind_at <= ? ORDER BY r.remind_at LIMIT 200",
        )
        .bind(&now)
        .fetch_all(&self.pool)
        .await?;
        for r in &due {
            // Solo si el usuario sigue teniendo acceso a la tarea.
            let space: Option<i64> = sqlx::query_scalar(
                "SELECT l.space_id FROM tasks t JOIN lists l ON l.id = t.list_id
                 JOIN effective_space_members m ON m.space_id = l.space_id AND m.user_id = ? WHERE t.id = ?",
            )
            .bind(r.user_id)
            .bind(r.task_id)
            .fetch_optional(&self.pool)
            .await?;
            sqlx::query("UPDATE reminders SET sent_at = ? WHERE id = ?")
                .bind(&now)
                .bind(r.id)
                .execute(&self.pool)
                .await?;
            if let Some(space_id) = space {
                let activity_id: i64 = sqlx::query_scalar(
                    "INSERT INTO activity (space_id, task_id, task_title, user_id, via, kind, data)
                     VALUES (?, ?, ?, ?, 'Recordatorio', 'reminder', ?) RETURNING id",
                )
                .bind(space_id)
                .bind(r.task_id)
                .bind(&r.task_title)
                .bind(r.user_id)
                .bind(json!({ "note": r.note }).to_string())
                .fetch_one(&self.pool)
                .await?;
                sqlx::query("INSERT OR IGNORE INTO notifications (user_id, activity_id) VALUES (?, ?)")
                    .bind(r.user_id)
                    .bind(activity_id)
                    .execute(&self.pool)
                    .await?;
            }
        }
        Ok(due)
    }

    pub async fn user_settings(&self, user_id: i64) -> Result<Value> {
        let raw: Option<String> = sqlx::query_scalar("SELECT data FROM user_settings WHERE user_id = ?")
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(raw.and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_else(|| json!({})))
    }

    /// Mezcla los valores indicados con los actuales (`null` borra una clave).
    pub async fn update_user_settings(&self, user_id: i64, patch: Value) -> Result<Value> {
        let Value::Object(patch) = patch else {
            return Err(Error::Invalid("los ajustes deben ser un objeto".into()));
        };
        let mut current = self.user_settings(user_id).await?;
        let obj = current.as_object_mut().expect("objeto");
        for (k, v) in patch {
            if v.is_null() {
                obj.remove(&k);
            } else {
                obj.insert(k, v);
            }
        }
        sqlx::query(
            "INSERT INTO user_settings (user_id, data) VALUES (?, ?)
             ON CONFLICT(user_id) DO UPDATE SET data = excluded.data",
        )
        .bind(user_id)
        .bind(current.to_string())
        .execute(&self.pool)
        .await?;
        Ok(current)
    }

    // =================================================================
    // Plantillas
    // =================================================================

    pub async fn list_templates(&self, a: &Actor, space_id: i64) -> Result<Vec<Template>> {
        self.require_space(a, space_id).await?;
        let rows: Vec<(i64, i64, String, String, String, String)> =
            sqlx::query_as("SELECT id, space_id, kind, name, data, created_at FROM templates WHERE space_id = ? ORDER BY kind, name")
                .bind(space_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .into_iter()
            .map(|(id, space_id, kind, name, data, created_at)| Template {
                id,
                space_id,
                kind,
                name,
                data: serde_json::from_str(&data).unwrap_or(Value::Null),
                created_at,
            })
            .collect())
    }

    async fn require_template(&self, a: &Actor, id: i64) -> Result<Template> {
        let space_id: i64 = sqlx::query_scalar("SELECT space_id FROM templates WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("plantilla {id}")))?;
        self.list_templates(a, space_id)
            .await
            .map_err(|_| Error::NotFound(format!("plantilla {id}")))?
            .into_iter()
            .find(|t| t.id == id)
            .ok_or_else(|| Error::NotFound(format!("plantilla {id}")))
    }

    /// Una tarea como plantilla: sus datos y las subtareas (un nivel).
    async fn task_snapshot(&self, a: &Actor, task: &Task) -> Result<Value> {
        let subtasks = self.list_tasks(a, TaskFilter { parent_id: Some(task.id), ..Default::default() }).await?;
        Ok(json!({
            "title": task.title,
            "description": task.description,
            "priority": task.priority,
            "tags": task.tags,
            "points": task.points,
            "recurrence": task.recurrence,
            "status": task.status_name,
            "fields": task.fields,
            "subtasks": subtasks.iter().map(|s| json!({
                "title": s.title, "description": s.description, "priority": s.priority, "tags": s.tags, "status": s.status_name
            })).collect::<Vec<_>>(),
        }))
    }

    async fn insert_template(&self, space_id: i64, kind: &str, name: &str, data: &Value) -> Result<i64> {
        Ok(sqlx::query_scalar("INSERT INTO templates (space_id, kind, name, data) VALUES (?, ?, ?, ?) RETURNING id")
            .bind(space_id)
            .bind(kind)
            .bind(required_name(name)?)
            .bind(data.to_string())
            .fetch_one(&self.pool)
            .await?)
    }

    pub async fn save_task_template(&self, a: &Actor, task_id: i64, name: &str) -> Result<Template> {
        let task = self.get_task(a, task_id).await?;
        let data = self.task_snapshot(a, &task).await?;
        let id = self.insert_template(task.space_id, "task", name, &data).await?;
        self.require_template(a, id).await
    }

    pub async fn save_list_template(&self, a: &Actor, list_id: i64, name: &str) -> Result<Template> {
        let list = self.get_list(a, list_id).await?;
        let statuses = self.statuses(a, list_id).await?;
        let tasks = self.list_tasks(a, TaskFilter { list_id: Some(list_id), top_level: true, ..Default::default() }).await?;
        let mut snapshots = Vec::new();
        for t in &tasks {
            snapshots.push(self.task_snapshot(a, t).await?);
        }
        let data = json!({
            "statuses": statuses.iter().map(|s| json!({ "name": s.name, "color": s.color, "is_done": s.is_done })).collect::<Vec<_>>(),
            "tasks": snapshots,
        });
        let id = self.insert_template(list.space_id, "list", name, &data).await?;
        self.require_template(a, id).await
    }

    pub async fn delete_template(&self, a: &Actor, id: i64) -> Result<()> {
        self.require_template(a, id).await?;
        sqlx::query("DELETE FROM templates WHERE id = ?").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// Crea una tarea (con sus subtareas) a partir de una instantánea.
    async fn create_from_snapshot(&self, a: &Actor, list_id: i64, parent_id: Option<i64>, snap: &Value, title: Option<&str>, same_space: bool) -> Result<Task> {
        let status_id = match snap.get("status").and_then(Value::as_str) {
            Some(name) => self.find_status(a, list_id, name).await?.map(|s| s.id),
            None => None,
        };
        let fields: Option<BTreeMap<String, Value>> = if same_space && parent_id.is_none() {
            snap.get("fields").and_then(Value::as_object).map(|o| o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        } else {
            None
        };
        let task = self
            .create_task(
                a,
                NewTask {
                    list_id: if parent_id.is_some() { None } else { Some(list_id) },
                    parent_id,
                    title: title.map(str::to_string).unwrap_or_else(|| snap["title"].as_str().unwrap_or("Tarea").to_string()),
                    description: snap.get("description").and_then(Value::as_str).map(str::to_string),
                    status_id,
                    priority: snap.get("priority").and_then(Value::as_i64),
                    tags: snap.get("tags").and_then(|t| serde_json::from_value(t.clone()).ok()),
                    points: snap.get("points").and_then(Value::as_f64),
                    recurrence: snap.get("recurrence").and_then(|r| serde_json::from_value(r.clone()).ok()),
                    fields,
                    ..Default::default()
                },
            )
            .await?;
        if let Some(subs) = snap.get("subtasks").and_then(Value::as_array) {
            for s in subs {
                Box::pin(self.create_from_snapshot(a, list_id, Some(task.id), s, None, same_space)).await?;
            }
        }
        Ok(task)
    }

    /// Aplica una plantilla: de tarea (en `list_id`) o de lista (nueva lista `name` en el espacio).
    pub async fn apply_template(&self, a: &Actor, id: i64, list_id: Option<i64>, space_id: Option<i64>, folder_id: Option<i64>, name: Option<&str>) -> Result<Value> {
        let tpl = self.require_template(a, id).await?;
        match tpl.kind.as_str() {
            "task" => {
                let list_id = list_id.ok_or_else(|| Error::Invalid("indica list_id".into()))?;
                let list = self.get_list(a, list_id).await?;
                let task = self.create_from_snapshot(a, list_id, None, &tpl.data, name, list.space_id == tpl.space_id).await?;
                Ok(serde_json::to_value(self.get_task(a, task.id).await?).unwrap_or(Value::Null))
            }
            _ => {
                let space_id = space_id.unwrap_or(tpl.space_id);
                let list = self
                    .create_list(a, NewList { space_id, name: name.unwrap_or(&tpl.name).to_string(), folder_id })
                    .await?;
                // Estados de la plantilla en lugar de los de por defecto.
                if let Some(statuses) = tpl.data.get("statuses").and_then(Value::as_array).filter(|s| !s.is_empty()) {
                    for (i, s) in statuses.iter().enumerate() {
                        sqlx::query("INSERT INTO statuses (list_id, name, color, position, is_done) VALUES (?, ?, ?, ?, ?)")
                            .bind(list.list.id)
                            .bind(s["name"].as_str().unwrap_or("Estado"))
                            .bind(s["color"].as_str().unwrap_or("#94a3b8"))
                            .bind(100.0 + i as f64)
                            .bind(s["is_done"].as_bool().unwrap_or(false))
                            .execute(&self.pool)
                            .await?;
                    }
                    for s in &list.statuses {
                        sqlx::query("DELETE FROM statuses WHERE id = ?").bind(s.id).execute(&self.pool).await?;
                    }
                }
                if let Some(tasks) = tpl.data.get("tasks").and_then(Value::as_array) {
                    for t in tasks {
                        self.create_from_snapshot(a, list.list.id, None, t, None, space_id == tpl.space_id).await?;
                    }
                }
                Ok(serde_json::to_value(self.get_list(a, list.list.id).await?).unwrap_or(Value::Null))
            }
        }
    }

    // =================================================================
    // Paneles y estadísticas
    // =================================================================

    pub async fn list_dashboards(&self, a: &Actor, space_id: i64) -> Result<Vec<Dashboard>> {
        self.require_space(a, space_id).await?;
        let rows: Vec<(i64, i64, String, String, f64)> =
            sqlx::query_as("SELECT id, space_id, name, widgets, position FROM dashboards WHERE space_id = ? ORDER BY position, id")
                .bind(space_id)
                .fetch_all(&self.pool)
                .await?;
        Ok(rows
            .into_iter()
            .map(|(id, space_id, name, widgets, position)| Dashboard {
                id,
                space_id,
                name,
                widgets: serde_json::from_str(&widgets).unwrap_or_else(|_| json!([])),
                position,
            })
            .collect())
    }

    async fn require_dashboard(&self, a: &Actor, id: i64) -> Result<Dashboard> {
        let space_id: i64 = sqlx::query_scalar("SELECT space_id FROM dashboards WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("panel {id}")))?;
        self.list_dashboards(a, space_id)
            .await
            .map_err(|_| Error::NotFound(format!("panel {id}")))?
            .into_iter()
            .find(|d| d.id == id)
            .ok_or_else(|| Error::NotFound(format!("panel {id}")))
    }

    pub async fn create_dashboard(&self, a: &Actor, space_id: i64, name: &str, widgets: Value) -> Result<Dashboard> {
        self.require_space(a, space_id).await?;
        let widgets = if widgets.is_array() { widgets } else { json!([]) };
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO dashboards (space_id, name, widgets, position)
             VALUES (?, ?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM dashboards WHERE space_id = ?)) RETURNING id",
        )
        .bind(space_id)
        .bind(required_name(name)?)
        .bind(widgets.to_string())
        .bind(space_id)
        .fetch_one(&self.pool)
        .await?;
        self.require_dashboard(a, id).await
    }

    pub async fn update_dashboard(&self, a: &Actor, id: i64, patch: DashboardPatch) -> Result<Dashboard> {
        let cur = self.require_dashboard(a, id).await?;
        let widgets = patch.widgets.unwrap_or(cur.widgets);
        if !widgets.is_array() {
            return Err(Error::Invalid("widgets debe ser una lista".into()));
        }
        sqlx::query("UPDATE dashboards SET name = ?, widgets = ?, position = ? WHERE id = ?")
            .bind(match patch.name {
                Some(n) => required_name(&n)?,
                None => cur.name,
            })
            .bind(widgets.to_string())
            .bind(patch.position.unwrap_or(cur.position))
            .bind(id)
            .execute(&self.pool)
            .await?;
        self.require_dashboard(a, id).await
    }

    pub async fn delete_dashboard(&self, a: &Actor, id: i64) -> Result<()> {
        self.require_dashboard(a, id).await?;
        sqlx::query("DELETE FROM dashboards WHERE id = ?").bind(id).execute(&self.pool).await?;
        Ok(())
    }

    /// Estadísticas del espacio (o de una lista) para los paneles.
    pub async fn space_stats(&self, a: &Actor, space_id: i64, list_id: Option<i64>) -> Result<SpaceStats> {
        self.space_stats_with(a, space_id, StatsFilter { list_id, ..Default::default() }).await
    }

    /// Estadísticas con filtros (los widgets configurables de los paneles): lista, responsable,
    /// etiqueta, prioridad, semanas de «completadas por semana» y días del tiempo registrado.
    pub async fn space_stats_with(&self, a: &Actor, space_id: i64, f: StatsFilter) -> Result<SpaceStats> {
        let list_id = f.list_id;
        self.require_space(a, space_id).await?;
        if let Some(l) = list_id {
            if self.get_list(a, l).await?.space_id != space_id {
                return Err(Error::Invalid("la lista es de otro espacio".into()));
            }
        }
        let today = crate::today();
        let today_s = today.format("%Y-%m-%d").to_string();
        let week_end = (today + Duration::days(6)).format("%Y-%m-%d").to_string();
        // Tareas del ámbito: (list) del espacio
        // Filtros (valores numéricos o texto escapado: van en el SQL).
        let mut extra = String::new();
        if let Some(u) = f.assignee {
            extra.push_str(&format!(" AND EXISTS (SELECT 1 FROM task_assignees fa WHERE fa.task_id = t.id AND fa.user_id = {u})"));
        }
        if let Some(tag) = f.tag.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            extra.push_str(&format!(" AND EXISTS (SELECT 1 FROM json_each(t.tags) WHERE lower(value) = lower('{}'))", tag.replace('\'', "''")));
        }
        if let Some(p) = f.priority {
            extra.push_str(&format!(" AND t.priority = {}", p.clamp(0, 4)));
        }
        let scope = format!(
            "FROM tasks t JOIN lists l ON l.id = t.list_id JOIN statuses s ON s.id = t.status_id
                     WHERE l.space_id = ?1 AND (?2 IS NULL OR t.list_id = ?2){extra}"
        );
        // Tiempo registrado: solo el de los últimos N días, si se pide.
        let since = f.days.map(|d| crate::auth::ts(chrono::Utc::now() - Duration::days(d.clamp(1, 3650))));
        let time_since = since.map(|s| format!(" AND e.started_at >= '{s}'")).unwrap_or_default();

        let (open, done, overdue, due_week, p_open, p_done): (i64, i64, i64, i64, f64, f64) = sqlx::query_as(&format!(
            "SELECT
               COALESCE(SUM(s.is_done = 0), 0),
               COALESCE(SUM(s.is_done = 1), 0),
               COALESCE(SUM(s.is_done = 0 AND t.due_date < ?3), 0),
               COALESCE(SUM(s.is_done = 0 AND t.due_date >= ?3 AND t.due_date <= ?4), 0),
               COALESCE(SUM(CASE WHEN s.is_done = 0 THEN t.points END), 0.0),
               COALESCE(SUM(CASE WHEN s.is_done = 1 THEN t.points END), 0.0)
             {scope}"
        ))
        .bind(space_id)
        .bind(list_id)
        .bind(&today_s)
        .bind(&week_end)
        .fetch_one(&self.pool)
        .await?;

        let time_seconds: i64 = sqlx::query_scalar(&format!(
            "SELECT CAST(COALESCE(SUM(ROUND((julianday(COALESCE(e.ended_at, {NOW})) - julianday(e.started_at)) * 86400)), 0) AS INTEGER)
             FROM time_entries e WHERE e.task_id IN (SELECT t.id {scope}){time_since}"
        ))
        .bind(space_id)
        .bind(list_id)
        .fetch_one(&self.pool)
        .await?;

        // Por estado: se agrupan por nombre (cada lista tiene los suyos).
        let by_status: Vec<CountBy> = sqlx::query_as(&format!(
            "SELECT s.name AS key, s.name AS label, MIN(s.color) AS color, COUNT(*) AS count {scope}
             GROUP BY s.name ORDER BY MIN(s.is_done), MIN(s.position)"
        ))
        .bind(space_id)
        .bind(list_id)
        .fetch_all(&self.pool)
        .await?;

        let by_priority: Vec<CountBy> = sqlx::query_as(&format!(
            "SELECT CAST(t.priority AS TEXT) AS key,
                    CASE t.priority WHEN 1 THEN 'Urgente' WHEN 2 THEN 'Alta' WHEN 3 THEN 'Normal' WHEN 4 THEN 'Baja' ELSE 'Sin prioridad' END AS label,
                    CASE t.priority WHEN 1 THEN '#e5484d' WHEN 2 THEN '#f5a524' WHEN 3 THEN '#3b82f6' ELSE '#a1a7b0' END AS color,
                    COUNT(*) AS count {scope} AND s.is_done = 0
             GROUP BY t.priority ORDER BY CASE t.priority WHEN 0 THEN 9 ELSE t.priority END"
        ))
        .bind(space_id)
        .bind(list_id)
        .fetch_all(&self.pool)
        .await?;

        let by_assignee: Vec<CountBy> = sqlx::query_as(&format!(
            "SELECT COALESCE(CAST(u.id AS TEXT), '0') AS key, COALESCE(u.name, 'Sin asignar') AS label, NULL AS color, COUNT(*) AS count
             FROM tasks t JOIN lists l ON l.id = t.list_id JOIN statuses s ON s.id = t.status_id
             LEFT JOIN task_assignees ta ON ta.task_id = t.id LEFT JOIN users u ON u.id = ta.user_id
             WHERE l.space_id = ?1 AND (?2 IS NULL OR t.list_id = ?2) AND s.is_done = 0{extra}
             GROUP BY u.id ORDER BY count DESC"
        ))
        .bind(space_id)
        .bind(list_id)
        .fetch_all(&self.pool)
        .await?;

        let by_list: Vec<CountBy> = sqlx::query_as(&format!(
            "SELECT CAST(l.id AS TEXT) AS key, l.name AS label, NULL AS color, COUNT(*) AS count {scope} AND s.is_done = 0
             GROUP BY l.id ORDER BY count DESC"
        ))
        .bind(space_id)
        .bind(list_id)
        .fetch_all(&self.pool)
        .await?;

        // Completadas por semana (8 por defecto, empezando en lunes).
        let weeks = f.weeks.unwrap_or(8).clamp(1, 52);
        let this_monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
        let first_monday = this_monday - Duration::weeks(weeks - 1);
        let completions: Vec<String> = sqlx::query_scalar(&format!(
            "SELECT t.completed_at {scope} AND t.completed_at IS NOT NULL AND t.completed_at >= ?3"
        ))
        .bind(space_id)
        .bind(list_id)
        // Un día de margen: se filtra después por el día local.
        .bind((first_monday - Duration::days(1)).format("%Y-%m-%d").to_string())
        .fetch_all(&self.pool)
        .await?;
        let completions: Vec<String> = completions.iter().map(|c| crate::local_day(c)).collect();
        let completed_per_week = (0..weeks)
            .map(|w| {
                let start = first_monday + Duration::weeks(w);
                let end = start + Duration::days(6);
                let (s, e) = (start.format("%Y-%m-%d").to_string(), end.format("%Y-%m-%d").to_string());
                CountBy {
                    label: start.format("%d/%m").to_string(),
                    color: None,
                    count: completions.iter().filter(|c| c.as_str() >= s.as_str() && c.as_str() <= e.as_str()).count() as i64,
                    key: s,
                }
            })
            .collect();

        let time_by_task: Vec<CountBy> = sqlx::query_as(&format!(
            "SELECT CAST(t.id AS TEXT) AS key, t.title AS label, NULL AS color,
                    CAST(SUM(ROUND((julianday(COALESCE(e.ended_at, {NOW})) - julianday(e.started_at)) * 86400)) AS INTEGER) AS count
             FROM time_entries e JOIN tasks t ON t.id = e.task_id JOIN lists l ON l.id = t.list_id
             WHERE l.space_id = ?1 AND (?2 IS NULL OR t.list_id = ?2){extra}{time_since}
             GROUP BY t.id ORDER BY count DESC LIMIT 10"
        ))
        .bind(space_id)
        .bind(list_id)
        .fetch_all(&self.pool)
        .await?;

        let overdue_tasks: Vec<TaskRef> = sqlx::query_as(&format!(
            "SELECT t.id, t.title, t.list_id, s.name AS status_name, s.color AS status_color, s.is_done
             {scope} AND s.is_done = 0 AND t.due_date < ?3 ORDER BY t.due_date LIMIT 20"
        ))
        .bind(space_id)
        .bind(list_id)
        .bind(&today_s)
        .fetch_all(&self.pool)
        .await?;

        Ok(SpaceStats {
            totals: StatsTotals {
                open,
                done,
                overdue,
                due_this_week: due_week,
                points_open: p_open,
                points_done: p_done,
                time_seconds,
            },
            by_status,
            by_priority,
            by_assignee,
            by_list,
            completed_per_week,
            time_by_task,
            overdue: overdue_tasks,
        })
    }
}


/// «HH:MM» válida (00:00–23:59), normalizada.
pub(crate) fn parse_hhmm(s: &str) -> Result<String> {
    chrono::NaiveTime::parse_from_str(s.trim(), "%H:%M")
        .map(|t| t.format("%H:%M").to_string())
        .map_err(|_| Error::Invalid(format!("hora no válida '{s}' (HH:MM)")))
}

/// Momento de un recordatorio relativo: `days` antes de la fecha límite, a la hora `time`, en la
/// zona horaria del servidor.
pub(crate) fn relative_moment(due: &str, days: i64, time: &str) -> Option<DateTime<Utc>> {
    use chrono::TimeZone;
    let day = chrono::NaiveDate::parse_from_str(due, "%Y-%m-%d").ok()? - chrono::Duration::days(days);
    let t = chrono::NaiveTime::parse_from_str(time, "%H:%M").ok()?;
    chrono::Local.from_local_datetime(&day.and_time(t)).earliest().map(|d| d.with_timezone(&Utc))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn setup() -> (Db, Actor) {
        let db = Db::open_in_memory().await.unwrap();
        let u = db
            .create_user(NewUser { username: "yo".into(), name: "Yo".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        (db, Actor::user(u.id))
    }

    #[tokio::test]
    async fn estadisticas_con_filtros() {
        let (db, a) = setup().await;
        let new = |title: &str, prio: i64, tags: &[&str], mine: bool| NewTask {
            list_id: Some(1),
            title: title.into(),
            priority: Some(prio),
            tags: Some(tags.iter().map(|t| t.to_string()).collect()),
            assignees: mine.then(|| vec![a.user_id]),
            ..Default::default()
        };
        let t1 = db.create_task(&a, new("Web", 1, &["web"], true)).await.unwrap();
        db.create_task(&a, new("Copy", 3, &["Web", "texto"], false)).await.unwrap();
        db.create_task(&a, new("Factura", 1, &["admin"], true)).await.unwrap();
        db.add_time_entry(&a, t1.id, NewTimeEntry { minutes: 30, ..Default::default() }).await.unwrap();
        let old = (chrono::Utc::now() - Duration::days(40)).to_rfc3339();
        db.add_time_entry(&a, t1.id, NewTimeEntry { minutes: 60, started_at: Some(old), ..Default::default() }).await.unwrap();

        let all = db.space_stats_with(&a, 1, StatsFilter::default()).await.unwrap();
        assert_eq!(all.totals.open, 3);
        assert_eq!(all.completed_per_week.len(), 8);
        let f = |filter: StatsFilter| db.space_stats_with(&a, 1, filter);
        assert_eq!(f(StatsFilter { tag: Some("WEB".into()), ..Default::default() }).await.unwrap().totals.open, 2, "etiqueta sin distinguir mayúsculas");
        assert_eq!(f(StatsFilter { assignee: Some(a.user_id), ..Default::default() }).await.unwrap().totals.open, 2);
        let urgent_mine = f(StatsFilter { assignee: Some(a.user_id), priority: Some(1), tag: Some("admin".into()), ..Default::default() }).await.unwrap();
        assert_eq!(urgent_mine.totals.open, 1);
        assert_eq!(urgent_mine.by_assignee.len(), 1);
        assert_eq!(f(StatsFilter { weeks: Some(4), ..Default::default() }).await.unwrap().completed_per_week.len(), 4);
        // Tiempo: todo (90 min) o los últimos 30 días (30 min)
        assert_eq!(all.totals.time_seconds, 90 * 60);
        let recent = f(StatsFilter { days: Some(30), ..Default::default() }).await.unwrap();
        assert_eq!((recent.totals.time_seconds, recent.time_by_task[0].count), (30 * 60, 30 * 60));
        // Una etiqueta con comillas no rompe nada
        assert_eq!(f(StatsFilter { tag: Some("o'brien".into()), ..Default::default() }).await.unwrap().totals.open, 0);
    }

    #[tokio::test]
    async fn docs_anidados_y_en_listas() {
        let (db, a) = setup().await;
        let doc = |title: &str, parent: Option<i64>, list: Option<i64>| NewDoc { space_id: 1, title: title.into(), parent_id: parent, list_id: list, ..Default::default() };
        let manual = db.create_doc(&a, doc("Manual", None, None)).await.unwrap().summary;
        let inst = db.create_doc(&a, doc("Instalación", Some(manual.id), Some(1))).await.unwrap().summary;
        assert_eq!((inst.parent_id, inst.list_id), (Some(manual.id), None), "una subpágina va con su doc, no en una lista");
        let linux = db.create_doc(&a, doc("Linux", Some(inst.id), None)).await.unwrap().summary;
        let acta = db.create_doc(&a, doc("Acta", None, Some(1))).await.unwrap().summary;
        assert_eq!(acta.list_id, Some(1));

        // Sin ciclos
        let ciclo = db.update_doc(&a, manual.id, DocPatch { parent_id: Some(Some(linux.id)), ..Default::default() }).await;
        assert!(ciclo.is_err());
        // Mover: el acta pasa a ser subpágina del manual (sale de la lista) y vuelve al primer nivel
        let moved = db.update_doc(&a, acta.id, DocPatch { parent_id: Some(Some(manual.id)), ..Default::default() }).await.unwrap().summary;
        assert_eq!((moved.parent_id, moved.list_id), (Some(manual.id), None));
        let back = db.update_doc(&a, acta.id, DocPatch { parent_id: Some(None), list_id: Some(Some(1)), ..Default::default() }).await.unwrap().summary;
        assert_eq!((back.parent_id, back.list_id), (None, Some(1)));

        // Exportar en Markdown: las subpáginas en la carpeta de su doc
        let files: Vec<String> = db.export_docs_markdown(&a, Some(1)).await.unwrap().into_iter().map(|(p, _)| p).collect();
        assert!(files.iter().any(|p| p.ends_with("/Manual/Instalación/Linux.md")), "{files:?}");
        // Exportar e importar conserva el árbol (aunque una subpágina se creara antes que su padre)
        let early = db.create_doc(&a, doc("Anexo", None, None)).await.unwrap().summary;
        let later = db.create_doc(&a, doc("Contenedor", None, None)).await.unwrap().summary;
        db.update_doc(&a, early.id, DocPatch { parent_id: Some(Some(later.id)), ..Default::default() }).await.unwrap();
        let export = db.export_json(&a, Some(1)).await.unwrap();
        let rep = db.import_json(&a, &export, false).await.unwrap();
        let copies = db.list_docs(&a, Some(rep.spaces[0].id), None).await.unwrap();
        let by = |t: &str| copies.iter().find(|d| d.title == t).unwrap().clone();
        assert_eq!(by("Linux").parent_id, Some(by("Instalación").id));
        assert_eq!(by("Anexo").parent_id, Some(by("Contenedor").id));
        assert!(by("Acta").list_id.is_some());

        // Borrar un doc borra sus subpáginas; borrar la lista deja sus docs en el espacio
        db.delete_doc(&a, manual.id).await.unwrap();
        assert!(db.get_doc(&a, linux.id).await.is_err());
        db.delete_list(&a, 1).await.unwrap();
        assert_eq!(db.get_doc(&a, acta.id).await.unwrap().summary.list_id, None);
    }

    #[tokio::test]
    async fn docs_con_markdown_y_menciones() {
        let (db, a) = setup().await;
        let t = db.create_task(&a, NewTask { list_id: Some(1), title: "Diseñar API".into(), ..Default::default() }).await.unwrap();
        let doc = db
            .create_doc(&a, NewDoc {
                space_id: 1,
                title: "Plan".into(),
                markdown: Some(format!("# Plan\n\nEmpezar por [@Diseñar API](elyptia://task/{}) y **probar**.", t.id)),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(doc.mentions[0].id, t.id);
        assert!(doc.markdown.starts_with("# Plan"));
        assert_eq!(db.task_detail(&a, t.id).await.unwrap().mentioned_in[0].title, "Plan");

        // Buscar por el texto
        assert_eq!(db.list_docs(&a, Some(1), Some("probar")).await.unwrap().len(), 1);
        assert!(db.list_docs(&a, Some(1), Some("nada")).await.unwrap().is_empty());

        // Añadir al final y reemplazar
        let doc = db.update_doc(&a, doc.summary.id, DocPatch { append_markdown: Some("- Hecho".into()), ..Default::default() }).await.unwrap();
        assert!(doc.markdown.ends_with("- Hecho"));
        let doc = db.update_doc(&a, doc.summary.id, DocPatch { markdown: Some("Nada".into()), ..Default::default() }).await.unwrap();
        assert!(doc.mentions.is_empty(), "al quitar la mención se olvida");

        // Contenido inválido
        assert!(matches!(
            db.update_doc(&a, doc.summary.id, DocPatch { content: Some(json!({ "type": "x" })), ..Default::default() }).await,
            Err(Error::Invalid(_))
        ));
        db.delete_doc(&a, doc.summary.id).await.unwrap();
    }

    #[tokio::test]
    async fn sprints_y_burndown() {
        let (db, a) = setup().await;
        let today = crate::today();
        let start = (today - Duration::days(2)).format("%Y-%m-%d").to_string();
        let end = (today + Duration::days(2)).format("%Y-%m-%d").to_string();
        let sprint = db.create_sprint(&a, 1, NewSprint { name: "Sprint 1".into(), start_date: start, end_date: end, goal: "Beta".into() }).await.unwrap();
        assert!(matches!(
            db.create_sprint(&a, 1, NewSprint { name: "x".into(), start_date: "2026-12-10".into(), end_date: "2026-12-01".into(), goal: String::new() }).await,
            Err(Error::Invalid(_))
        ));
        let mk = |title: &str, points: f64| NewTask { list_id: Some(1), title: title.into(), sprint_id: Some(sprint.id), points: Some(points), ..Default::default() };
        let t1 = db.create_task(&a, mk("A", 3.0)).await.unwrap();
        db.create_task(&a, mk("B", 5.0)).await.unwrap();
        db.complete_task(&a, t1.id).await.unwrap();
        assert!(db.get_task(&a, t1.id).await.unwrap().completed_at.is_some());

        let r = db.sprint_report(&a, sprint.id).await.unwrap();
        assert_eq!((r.unit.as_str(), r.total, r.done, r.total_tasks, r.done_tasks), ("points", 8.0, 3.0, 2, 1));
        assert_eq!(r.burndown.len(), 5);
        assert_eq!(r.burndown[0].ideal, 8.0);
        assert_eq!(r.burndown[4].ideal, 0.0);
        assert_eq!(r.burndown[2].remaining, Some(5.0), "hoy");
        assert_eq!(r.burndown[4].remaining, None, "futuro");
        assert_eq!(db.current_sprint(&a, 1).await.unwrap().unwrap().id, sprint.id);

        // Reabrir borra la fecha de completado
        db.update_task(&a, t1.id, TaskPatch { status_id: Some(db.statuses(&a, 1).await.unwrap()[0].id), ..Default::default() }).await.unwrap();
        assert!(db.get_task(&a, t1.id).await.unwrap().completed_at.is_none());
        assert!(matches!(
            db.update_task(&a, t1.id, TaskPatch { points: Some(Some(-1.0)), ..Default::default() }).await,
            Err(Error::Invalid(_))
        ));
    }

    #[tokio::test]
    async fn recordatorios() {
        let (db, a) = setup().await;
        let t = db.create_task(&a, NewTask { list_id: Some(1), title: "Llamar".into(), ..Default::default() }).await.unwrap();
        let past = ts(Utc::now() - Duration::minutes(1));
        let future = ts(Utc::now() + Duration::hours(1));
        db.add_reminder(&a, t.id, NewReminder { remind_at: past, note: "¡Ya!".into(), ..Default::default() }).await.unwrap();
        db.add_reminder(&a, t.id, NewReminder { remind_at: future, note: String::new(), ..Default::default() }).await.unwrap();
        assert_eq!(db.task_detail(&a, t.id).await.unwrap().reminders.len(), 2);

        let fired = db.fire_due_reminders().await.unwrap();
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].note, "¡Ya!");
        assert!(db.fire_due_reminders().await.unwrap().is_empty(), "no se repite");
        let inbox = db.inbox(&a, true, 10).await.unwrap();
        assert_eq!(inbox[0].activity.kind, "reminder");
        assert_eq!(db.task_detail(&a, t.id).await.unwrap().reminders.len(), 1);
        assert!(matches!(db.add_reminder(&a, t.id, NewReminder { remind_at: "mañana".into(), note: String::new(), ..Default::default() }).await, Err(Error::Invalid(_))));
    }

    #[tokio::test]
    async fn ajustes_de_usuario() {
        let (db, a) = setup().await;
        db.update_user_settings(a.user_id, json!({ "ntfy_url": "https://ntfy.sh/mi-tema" })).await.unwrap();
        db.update_user_settings(a.user_id, json!({ "browser": true })).await.unwrap();
        let s = db.update_user_settings(a.user_id, json!({ "browser": null })).await.unwrap();
        assert_eq!(s, json!({ "ntfy_url": "https://ntfy.sh/mi-tema" }));
    }

    #[tokio::test]
    async fn plantillas() {
        let (db, a) = setup().await;
        let parent = db
            .create_task(&a, NewTask { list_id: Some(1), title: "Onboarding".into(), priority: Some(2), tags: Some(vec!["rrhh".into()]), ..Default::default() })
            .await
            .unwrap();
        for s in ["Cuenta de correo", "Portátil"] {
            db.create_task(&a, NewTask { parent_id: Some(parent.id), title: s.into(), ..Default::default() }).await.unwrap();
        }
        let tpl = db.save_task_template(&a, parent.id, "Alta de empleado").await.unwrap();
        let created = db.apply_template(&a, tpl.id, Some(1), None, None, Some("Onboarding de Ana")).await.unwrap();
        let id = created["id"].as_i64().unwrap();
        let d = db.task_detail(&a, id).await.unwrap();
        assert_eq!((d.task.title.as_str(), d.task.priority, d.subtasks.len()), ("Onboarding de Ana", 2, 2));
        assert_eq!(d.task.tags, vec!["rrhh"]);

        // Plantilla de lista con estados propios
        db.create_status(&a, 1, NewStatus { name: "Bloqueado".into(), color: None, is_done: None }).await.unwrap();
        let ltpl = db.save_list_template(&a, 1, "Proyecto tipo").await.unwrap();
        let list = db.apply_template(&a, ltpl.id, None, Some(1), None, Some("Proyecto nuevo")).await.unwrap();
        let lid = list["id"].as_i64().unwrap();
        let names: Vec<String> = db.statuses(&a, lid).await.unwrap().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["Por hacer", "En progreso", "Hecho", "Bloqueado"]);
        let tasks = db.list_tasks(&a, TaskFilter { list_id: Some(lid), ..Default::default() }).await.unwrap();
        assert_eq!(tasks.len(), 6, "2 tareas principales con 2 subtareas cada una");
        assert_eq!(db.list_templates(&a, 1).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn paneles_y_estadisticas() {
        let (db, a) = setup().await;
        let yesterday = (crate::today() - Duration::days(1)).format("%Y-%m-%d").to_string();
        let t1 = db.create_task(&a, NewTask { list_id: Some(1), title: "A".into(), priority: Some(1), due_date: Some(yesterday), points: Some(3.0), ..Default::default() }).await.unwrap();
        let t2 = db.create_task(&a, NewTask { list_id: Some(1), title: "B".into(), assignees: Some(vec![a.user_id]), points: Some(2.0), ..Default::default() }).await.unwrap();
        db.complete_task(&a, t2.id).await.unwrap();
        db.add_time_entry(&a, t1.id, NewTimeEntry { minutes: 30, ..Default::default() }).await.unwrap();

        let s = db.space_stats(&a, 1, None).await.unwrap();
        assert_eq!((s.totals.open, s.totals.done, s.totals.overdue), (1, 1, 1));
        assert_eq!((s.totals.points_open, s.totals.points_done), (3.0, 2.0));
        assert_eq!(s.totals.time_seconds, 1800);
        assert_eq!(s.by_priority[0].label, "Urgente");
        assert_eq!(s.overdue[0].title, "A");
        assert_eq!(s.completed_per_week.len(), 8);
        assert_eq!(s.completed_per_week[7].count, 1);
        assert_eq!(s.time_by_task[0].count, 1800);

        let d = db.create_dashboard(&a, 1, "Resumen", json!([{ "type": "by_status" }])).await.unwrap();
        let d = db.update_dashboard(&a, d.id, DashboardPatch { name: Some("General".into()), ..Default::default() }).await.unwrap();
        assert_eq!((d.name.as_str(), d.widgets[0]["type"].as_str()), ("General", Some("by_status")));
        db.delete_dashboard(&a, d.id).await.unwrap();
        assert!(db.list_dashboards(&a, 1).await.unwrap().is_empty());
    }
}
