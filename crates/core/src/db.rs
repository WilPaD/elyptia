use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use crate::models::*;
use crate::{Error, Result};

const TASK_SELECT: &str = "
SELECT t.id, t.list_id, l.name AS list_name, t.parent_id, t.status_id,
       s.name AS status_name, s.color AS status_color, s.is_done AS is_done,
       t.title, t.description, t.priority, t.due_date, t.tags, t.position,
       (SELECT COUNT(*) FROM tasks c WHERE c.parent_id = t.id) AS subtask_count,
       t.created_at, t.updated_at
FROM tasks t
JOIN statuses s ON s.id = t.status_id
JOIN lists l ON l.id = t.list_id";

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";
const POSITION_STEP: f64 = 1024.0;

const DEFAULT_STATUSES: [(&str, &str, bool); 3] = [
    ("Por hacer", "#94a3b8", false),
    ("En progreso", "#3b82f6", false),
    ("Hecho", "#22c55e", true),
];

#[derive(Clone)]
pub struct Db {
    pool: SqlitePool,
}

impl Db {
    /// Ruta por defecto: `$ORBITA_DB` o `~/.local/share/orbita/orbita.db`.
    pub fn default_path() -> PathBuf {
        if let Ok(p) = std::env::var("ORBITA_DB") {
            if !p.trim().is_empty() {
                return PathBuf::from(p);
            }
        }
        dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("orbita")
            .join("orbita.db")
    }

    pub async fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        let opts = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(5))
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(8)
            .connect_with(opts)
            .await?;
        Self::init(pool).await
    }

    /// Base de datos en memoria (para pruebas).
    pub async fn open_in_memory() -> Result<Self> {
        let opts = SqliteConnectOptions::new()
            .in_memory(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await?;
        Self::init(pool).await
    }

    async fn init(pool: SqlitePool) -> Result<Self> {
        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Self { pool })
    }

    /// Número que cambia con cada modificación de datos.
    pub async fn revision(&self) -> Result<i64> {
        Ok(sqlx::query_scalar("SELECT rev FROM meta WHERE id = 1")
            .fetch_one(&self.pool)
            .await?)
    }

    // ---------- Espacios ----------

    pub async fn tree(&self) -> Result<Vec<SpaceTree>> {
        let spaces: Vec<Space> = sqlx::query_as("SELECT * FROM spaces ORDER BY position, id")
            .fetch_all(&self.pool)
            .await?;
        let lists: Vec<List> = sqlx::query_as("SELECT * FROM lists ORDER BY position, id")
            .fetch_all(&self.pool)
            .await?;
        let statuses: Vec<Status> =
            sqlx::query_as("SELECT * FROM statuses ORDER BY position, id")
                .fetch_all(&self.pool)
                .await?;

        Ok(spaces
            .into_iter()
            .map(|space| {
                let lists = lists
                    .iter()
                    .filter(|l| l.space_id == space.id)
                    .map(|l| ListTree {
                        list: l.clone(),
                        statuses: statuses
                            .iter()
                            .filter(|s| s.list_id == l.id)
                            .cloned()
                            .collect(),
                    })
                    .collect();
                SpaceTree { space, lists }
            })
            .collect())
    }

    pub async fn get_space(&self, id: i64) -> Result<Space> {
        sqlx::query_as("SELECT * FROM spaces WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("espacio {id}")))
    }

    pub async fn create_space(&self, new: NewSpace) -> Result<Space> {
        let name = required_name(&new.name)?;
        let color = new.color.unwrap_or_else(|| "#14b8a6".into());
        Ok(sqlx::query_as(
            "INSERT INTO spaces (name, color, position)
             VALUES (?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM spaces))
             RETURNING *",
        )
        .bind(name)
        .bind(color)
        .fetch_one(&self.pool)
        .await?)
    }

    pub async fn update_space(&self, id: i64, patch: SpacePatch) -> Result<Space> {
        let cur = self.get_space(id).await?;
        let name = match patch.name {
            Some(n) => required_name(&n)?,
            None => cur.name,
        };
        Ok(sqlx::query_as(
            "UPDATE spaces SET name = ?, color = ?, position = ? WHERE id = ? RETURNING *",
        )
        .bind(name)
        .bind(patch.color.unwrap_or(cur.color))
        .bind(patch.position.unwrap_or(cur.position))
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    pub async fn delete_space(&self, id: i64) -> Result<()> {
        let res = sqlx::query("DELETE FROM spaces WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound(format!("espacio {id}")));
        }
        Ok(())
    }

    // ---------- Listas ----------

    pub async fn get_list(&self, id: i64) -> Result<List> {
        sqlx::query_as("SELECT * FROM lists WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("lista {id}")))
    }

    /// Crea la lista con los estados por defecto.
    pub async fn create_list(&self, new: NewList) -> Result<ListTree> {
        let name = required_name(&new.name)?;
        self.get_space(new.space_id).await?;

        let mut tx = self.pool.begin().await?;
        let list: List = sqlx::query_as(
            "INSERT INTO lists (space_id, name, position)
             VALUES (?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM lists WHERE space_id = ?))
             RETURNING *",
        )
        .bind(new.space_id)
        .bind(name)
        .bind(new.space_id)
        .fetch_one(&mut *tx)
        .await?;

        let mut statuses = Vec::new();
        for (i, (name, color, done)) in DEFAULT_STATUSES.iter().enumerate() {
            let s: Status = sqlx::query_as(
                "INSERT INTO statuses (list_id, name, color, position, is_done)
                 VALUES (?, ?, ?, ?, ?) RETURNING *",
            )
            .bind(list.id)
            .bind(name)
            .bind(color)
            .bind((i + 1) as f64)
            .bind(done)
            .fetch_one(&mut *tx)
            .await?;
            statuses.push(s);
        }
        tx.commit().await?;
        Ok(ListTree { list, statuses })
    }

    pub async fn update_list(&self, id: i64, patch: ListPatch) -> Result<List> {
        let cur = self.get_list(id).await?;
        let name = match patch.name {
            Some(n) => required_name(&n)?,
            None => cur.name,
        };
        if let Some(space_id) = patch.space_id {
            self.get_space(space_id).await?;
        }
        Ok(sqlx::query_as(
            "UPDATE lists SET name = ?, position = ?, space_id = ? WHERE id = ? RETURNING *",
        )
        .bind(name)
        .bind(patch.position.unwrap_or(cur.position))
        .bind(patch.space_id.unwrap_or(cur.space_id))
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    pub async fn delete_list(&self, id: i64) -> Result<()> {
        let res = sqlx::query("DELETE FROM lists WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound(format!("lista {id}")));
        }
        Ok(())
    }

    // ---------- Estados ----------

    pub async fn statuses(&self, list_id: i64) -> Result<Vec<Status>> {
        Ok(
            sqlx::query_as("SELECT * FROM statuses WHERE list_id = ? ORDER BY position, id")
                .bind(list_id)
                .fetch_all(&self.pool)
                .await?,
        )
    }

    pub async fn get_status(&self, id: i64) -> Result<Status> {
        sqlx::query_as("SELECT * FROM statuses WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("estado {id}")))
    }

    /// Busca un estado por nombre (sin distinguir mayúsculas).
    pub async fn find_status(&self, list_id: i64, name: &str) -> Result<Option<Status>> {
        let wanted = name.trim().to_lowercase();
        Ok(self
            .statuses(list_id)
            .await?
            .into_iter()
            .find(|s| s.name.to_lowercase() == wanted))
    }

    pub async fn create_status(&self, list_id: i64, new: NewStatus) -> Result<Status> {
        let name = required_name(&new.name)?;
        self.get_list(list_id).await?;
        Ok(sqlx::query_as(
            "INSERT INTO statuses (list_id, name, color, position, is_done)
             VALUES (?, ?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM statuses WHERE list_id = ?), ?)
             RETURNING *",
        )
        .bind(list_id)
        .bind(name)
        .bind(new.color.unwrap_or_else(|| "#94a3b8".into()))
        .bind(list_id)
        .bind(new.is_done.unwrap_or(false))
        .fetch_one(&self.pool)
        .await?)
    }

    pub async fn update_status(&self, id: i64, patch: StatusPatch) -> Result<Status> {
        let cur = self.get_status(id).await?;
        let name = match patch.name {
            Some(n) => required_name(&n)?,
            None => cur.name,
        };
        Ok(sqlx::query_as(
            "UPDATE statuses SET name = ?, color = ?, is_done = ?, position = ? WHERE id = ? RETURNING *",
        )
        .bind(name)
        .bind(patch.color.unwrap_or(cur.color))
        .bind(patch.is_done.unwrap_or(cur.is_done))
        .bind(patch.position.unwrap_or(cur.position))
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Elimina un estado; sus tareas pasan al primer estado restante de la lista.
    pub async fn delete_status(&self, id: i64) -> Result<()> {
        let status = self.get_status(id).await?;
        let target = self
            .statuses(status.list_id)
            .await?
            .into_iter()
            .find(|s| s.id != id)
            .ok_or_else(|| Error::Invalid("una lista necesita al menos un estado".into()))?;

        let mut tx = self.pool.begin().await?;
        sqlx::query(&format!(
            "UPDATE tasks SET status_id = ?, updated_at = {NOW} WHERE status_id = ?"
        ))
        .bind(target.id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM statuses WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    // ---------- Tareas ----------

    pub async fn list_tasks(&self, f: TaskFilter) -> Result<Vec<Task>> {
        let mut qb = QueryBuilder::<Sqlite>::new(TASK_SELECT);
        qb.push(" WHERE 1 = 1");
        if let Some(v) = f.list_id {
            qb.push(" AND t.list_id = ").push_bind(v);
        }
        if let Some(v) = f.space_id {
            qb.push(" AND l.space_id = ").push_bind(v);
        }
        if let Some(v) = f.status_id {
            qb.push(" AND t.status_id = ").push_bind(v);
        }
        if let Some(v) = f.parent_id {
            qb.push(" AND t.parent_id = ").push_bind(v);
        }
        if f.top_level {
            qb.push(" AND t.parent_id IS NULL");
        }
        if f.include_done == Some(false) {
            qb.push(" AND s.is_done = 0");
        }
        if let Some(q) = f.q.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
            let pattern = format!("%{q}%");
            qb.push(" AND (t.title LIKE ")
                .push_bind(pattern.clone())
                .push(" OR t.description LIKE ")
                .push_bind(pattern)
                .push(")");
        }
        qb.push(" ORDER BY l.position, l.id, s.position, t.position, t.id LIMIT ")
            .push_bind(f.limit.unwrap_or(1000).clamp(1, 5000));

        let rows: Vec<TaskRow> = qb.build_query_as().fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(Task::from).collect())
    }

    pub async fn get_task(&self, id: i64) -> Result<Task> {
        let row: Option<TaskRow> = sqlx::query_as(&format!("{TASK_SELECT} WHERE t.id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(Task::from)
            .ok_or_else(|| Error::NotFound(format!("tarea {id}")))
    }

    pub async fn task_detail(&self, id: i64) -> Result<TaskDetail> {
        let task = self.get_task(id).await?;
        let subtasks = self
            .list_tasks(TaskFilter {
                parent_id: Some(id),
                ..Default::default()
            })
            .await?;
        let comments = self.comments(id).await?;
        let statuses = self.statuses(task.list_id).await?;
        Ok(TaskDetail {
            task,
            subtasks,
            comments,
            statuses,
        })
    }

    pub async fn create_task(&self, new: NewTask) -> Result<Task> {
        let title = required_name(&new.title)?;

        let list_id = match (new.parent_id, new.list_id) {
            (Some(parent_id), list_id) => {
                let parent = self.get_task(parent_id).await?;
                if list_id.is_some_and(|l| l != parent.list_id) {
                    return Err(Error::Invalid(
                        "una subtarea debe estar en la misma lista que su tarea padre".into(),
                    ));
                }
                parent.list_id
            }
            (None, Some(list_id)) => list_id,
            (None, None) => return Err(Error::Invalid("list_id es obligatorio".into())),
        };
        self.get_list(list_id).await?;

        let status_id = self.resolve_status(list_id, new.status_id).await?;
        let priority = validate_priority(new.priority.unwrap_or(PRIORITY_NONE))?;
        let due_date = validate_date(new.due_date)?;
        let tags = normalize_tags(new.tags.unwrap_or_default());
        let position = self.next_position(status_id).await?;

        let id: i64 = sqlx::query_scalar(
            "INSERT INTO tasks (list_id, parent_id, status_id, title, description, priority, due_date, tags, position)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(list_id)
        .bind(new.parent_id)
        .bind(status_id)
        .bind(title)
        .bind(new.description.unwrap_or_default())
        .bind(priority)
        .bind(due_date)
        .bind(tags_json(&tags))
        .bind(position)
        .fetch_one(&self.pool)
        .await?;

        self.get_task(id).await
    }

    pub async fn update_task(&self, id: i64, patch: TaskPatch) -> Result<Task> {
        let cur = self.get_task(id).await?;

        let title = match patch.title {
            Some(t) => required_name(&t)?,
            None => cur.title.clone(),
        };
        let description = patch.description.unwrap_or(cur.description.clone());
        let priority = validate_priority(patch.priority.unwrap_or(cur.priority))?;
        let due_date = match patch.due_date {
            Some(d) => validate_date(d)?,
            None => cur.due_date.clone(),
        };
        let tags = patch.tags.map(normalize_tags).unwrap_or(cur.tags.clone());

        // Cambio de lista: el estado se mapea por nombre o pasa al primero.
        let list_id = patch.list_id.unwrap_or(cur.list_id);
        let list_changed = list_id != cur.list_id;
        let mut parent_id = cur.parent_id;
        let status_id = if list_changed {
            self.get_list(list_id).await?;
            parent_id = None;
            match patch.status_id {
                Some(s) => self.resolve_status(list_id, Some(s)).await?,
                None => match self.find_status(list_id, &cur.status_name).await? {
                    Some(s) => s.id,
                    None => self.resolve_status(list_id, None).await?,
                },
            }
        } else {
            match patch.status_id {
                Some(s) => self.resolve_status(list_id, Some(s)).await?,
                None => cur.status_id,
            }
        };

        if let Some(new_parent) = patch.parent_id {
            parent_id = match new_parent {
                None => None,
                Some(p) => {
                    if p == id {
                        return Err(Error::Invalid("una tarea no puede ser su propia madre".into()));
                    }
                    let parent = self.get_task(p).await?;
                    if parent.list_id != list_id {
                        return Err(Error::Invalid(
                            "la tarea padre debe estar en la misma lista".into(),
                        ));
                    }
                    if self.is_descendant(id, p).await? {
                        return Err(Error::Invalid(
                            "no se puede asignar como padre a una subtarea propia".into(),
                        ));
                    }
                    Some(p)
                }
            };
        }

        let position = match patch.position {
            Some(p) => p,
            None if status_id != cur.status_id => self.next_position(status_id).await?,
            None => cur.position,
        };

        let first_status = if list_changed {
            Some(self.resolve_status(list_id, None).await?)
        } else {
            None
        };

        let mut tx = self.pool.begin().await?;
        sqlx::query(&format!(
            "UPDATE tasks SET title = ?, description = ?, status_id = ?, priority = ?, due_date = ?,
                 tags = ?, position = ?, list_id = ?, parent_id = ?, updated_at = {NOW}
             WHERE id = ?"
        ))
        .bind(title)
        .bind(description)
        .bind(status_id)
        .bind(priority)
        .bind(due_date)
        .bind(tags_json(&tags))
        .bind(position)
        .bind(list_id)
        .bind(parent_id)
        .bind(id)
        .execute(&mut *tx)
        .await?;

        if let Some(first_status) = first_status {
            // Las subtareas acompañan a la tarea a la nueva lista.
            sqlx::query(&format!(
                "WITH RECURSIVE d(id) AS (
                     SELECT id FROM tasks WHERE parent_id = ?1
                     UNION ALL
                     SELECT t.id FROM tasks t JOIN d ON t.parent_id = d.id
                 )
                 UPDATE tasks SET list_id = ?2,
                     status_id = COALESCE(
                         (SELECT ns.id FROM statuses ns JOIN statuses os ON os.id = tasks.status_id
                          WHERE ns.list_id = ?2 AND ns.name = os.name),
                         ?3),
                     updated_at = {NOW}
                 WHERE id IN (SELECT id FROM d)"
            ))
            .bind(id)
            .bind(list_id)
            .bind(first_status)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;

        self.get_task(id).await
    }

    /// Marca la tarea como terminada (primer estado "hecho" de su lista).
    pub async fn complete_task(&self, id: i64) -> Result<Task> {
        let task = self.get_task(id).await?;
        let statuses = self.statuses(task.list_id).await?;
        let done = statuses
            .iter()
            .find(|s| s.is_done)
            .or(statuses.last())
            .ok_or_else(|| Error::Invalid("la lista no tiene estados".into()))?;
        self.update_task(
            id,
            TaskPatch {
                status_id: Some(done.id),
                ..Default::default()
            },
        )
        .await
    }

    pub async fn delete_task(&self, id: i64) -> Result<()> {
        let res = sqlx::query("DELETE FROM tasks WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        if res.rows_affected() == 0 {
            return Err(Error::NotFound(format!("tarea {id}")));
        }
        Ok(())
    }

    // ---------- Comentarios ----------

    pub async fn comments(&self, task_id: i64) -> Result<Vec<Comment>> {
        Ok(
            sqlx::query_as("SELECT * FROM comments WHERE task_id = ? ORDER BY id")
                .bind(task_id)
                .fetch_all(&self.pool)
                .await?,
        )
    }

    pub async fn add_comment(&self, task_id: i64, new: NewComment) -> Result<Comment> {
        let body = new.body.trim();
        if body.is_empty() {
            return Err(Error::Invalid("el comentario está vacío".into()));
        }
        self.get_task(task_id).await?;
        let author = new
            .author
            .map(|a| a.trim().to_string())
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| "yo".into());
        Ok(sqlx::query_as(
            "INSERT INTO comments (task_id, author, body) VALUES (?, ?, ?) RETURNING *",
        )
        .bind(task_id)
        .bind(author)
        .bind(body)
        .fetch_one(&self.pool)
        .await?)
    }

    // ---------- Auxiliares ----------

    /// Devuelve el estado indicado (si pertenece a la lista) o el primero de la lista.
    async fn resolve_status(&self, list_id: i64, status_id: Option<i64>) -> Result<i64> {
        let statuses = self.statuses(list_id).await?;
        match status_id {
            Some(sid) => statuses
                .iter()
                .find(|s| s.id == sid)
                .map(|s| s.id)
                .ok_or_else(|| {
                    Error::Invalid(format!("el estado {sid} no pertenece a la lista {list_id}"))
                }),
            None => statuses
                .first()
                .map(|s| s.id)
                .ok_or_else(|| Error::Invalid("la lista no tiene estados".into())),
        }
    }

    async fn next_position(&self, status_id: i64) -> Result<f64> {
        let max: Option<f64> =
            sqlx::query_scalar("SELECT MAX(position) FROM tasks WHERE status_id = ?")
                .bind(status_id)
                .fetch_one(&self.pool)
                .await?;
        Ok(max.unwrap_or(0.0) + POSITION_STEP)
    }

    /// ¿Es `candidate` descendiente de `ancestor`?
    async fn is_descendant(&self, ancestor: i64, candidate: i64) -> Result<bool> {
        let n: i64 = sqlx::query_scalar(
            "WITH RECURSIVE d(id) AS (
                 SELECT id FROM tasks WHERE parent_id = ?1
                 UNION ALL
                 SELECT t.id FROM tasks t JOIN d ON t.parent_id = d.id
             )
             SELECT COUNT(*) FROM d WHERE id = ?2",
        )
        .bind(ancestor)
        .bind(candidate)
        .fetch_one(&self.pool)
        .await?;
        Ok(n > 0)
    }
}

fn required_name(s: &str) -> Result<String> {
    let s = s.trim();
    if s.is_empty() {
        return Err(Error::Invalid("el nombre no puede estar vacío".into()));
    }
    Ok(s.to_string())
}

fn validate_priority(p: i64) -> Result<i64> {
    if (PRIORITY_NONE..=PRIORITY_MAX).contains(&p) {
        Ok(p)
    } else {
        Err(Error::Invalid(
            "la prioridad debe ser 0 (ninguna), 1 (urgente), 2 (alta), 3 (normal) o 4 (baja)".into(),
        ))
    }
}

fn validate_date(d: Option<String>) -> Result<Option<String>> {
    match d.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) => chrono::NaiveDate::parse_from_str(&s, "%Y-%m-%d")
            .map(|_| Some(s.clone()))
            .map_err(|_| Error::Invalid(format!("fecha inválida '{s}', usa AAAA-MM-DD"))),
    }
}

fn normalize_tags(tags: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t = t.trim().to_string();
        if !t.is_empty() && !out.iter().any(|o| o.eq_ignore_ascii_case(&t)) {
            out.push(t);
        }
    }
    out
}

fn tags_json(tags: &[String]) -> String {
    serde_json::to_string(tags).unwrap_or_else(|_| "[]".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn flujo_basico() {
        let db = Db::open_in_memory().await.unwrap();
        let tree = db.tree().await.unwrap();
        assert_eq!(tree.len(), 1, "debe existir el espacio inicial");

        let space = db
            .create_space(NewSpace { name: "Trabajo".into(), color: None })
            .await
            .unwrap();
        let list = db
            .create_list(NewList { space_id: space.id, name: "Sprint".into() })
            .await
            .unwrap();
        assert_eq!(list.statuses.len(), 3);

        let task = db
            .create_task(NewTask {
                list_id: Some(list.list.id),
                title: "Escribir API".into(),
                priority: Some(2),
                due_date: Some("2026-12-31".into()),
                tags: Some(vec!["rust".into(), "Rust".into(), " api ".into()]),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(task.status_name, "Por hacer");
        assert_eq!(task.tags, vec!["rust", "api"]);

        let sub = db
            .create_task(NewTask {
                parent_id: Some(task.id),
                title: "Rutas".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        assert_eq!(sub.list_id, list.list.id);
        assert_eq!(db.get_task(task.id).await.unwrap().subtask_count, 1);

        // Ciclo prohibido
        let err = db
            .update_task(task.id, TaskPatch { parent_id: Some(Some(sub.id)), ..Default::default() })
            .await;
        assert!(matches!(err, Err(Error::Invalid(_))));

        let done = db.complete_task(task.id).await.unwrap();
        assert!(done.is_done);

        // Mover a otra lista arrastra las subtareas y mapea estados por nombre
        let moved = db
            .update_task(task.id, TaskPatch { list_id: Some(1), ..Default::default() })
            .await
            .unwrap();
        assert_eq!(moved.list_id, 1);
        assert_eq!(moved.status_name, "Hecho");
        assert_eq!(db.get_task(sub.id).await.unwrap().list_id, 1);

        let cleared = db
            .update_task(task.id, TaskPatch { due_date: Some(None), ..Default::default() })
            .await
            .unwrap();
        assert_eq!(cleared.due_date, None);

        db.add_comment(task.id, NewComment { author: Some("agente".into()), body: "Hecho".into() })
            .await
            .unwrap();
        let detail = db.task_detail(task.id).await.unwrap();
        assert_eq!(detail.comments.len(), 1);
        assert_eq!(detail.subtasks.len(), 1);

        let rev_before = db.revision().await.unwrap();
        db.delete_task(task.id).await.unwrap();
        assert!(db.revision().await.unwrap() > rev_before);
        assert!(matches!(db.get_task(sub.id).await, Err(Error::NotFound(_))));
    }

    #[tokio::test]
    async fn borrar_estado_mueve_tareas() {
        let db = Db::open_in_memory().await.unwrap();
        let statuses = db.statuses(1).await.unwrap();
        let t = db
            .create_task(NewTask {
                list_id: Some(1),
                title: "x".into(),
                status_id: Some(statuses[1].id),
                ..Default::default()
            })
            .await
            .unwrap();
        db.delete_status(statuses[1].id).await.unwrap();
        assert_eq!(db.get_task(t.id).await.unwrap().status_id, statuses[0].id);
    }
}
