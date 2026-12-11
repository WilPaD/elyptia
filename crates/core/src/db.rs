use std::path::{Path, PathBuf};
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use crate::models::*;
use crate::{Error, Result};

const TASK_SELECT: &str = "
SELECT t.id, t.list_id, l.name AS list_name, l.space_id AS space_id, t.parent_id, t.status_id,
       s.name AS status_name, s.color AS status_color, s.is_done AS is_done,
       t.title, t.description, t.priority, t.due_date, t.tags, t.position,
       (SELECT COUNT(*) FROM tasks c WHERE c.parent_id = t.id) AS subtask_count,
       t.created_at, t.updated_at,
       cu.name AS created_by_name, uu.name AS updated_by_name, t.created_via, t.updated_via
FROM tasks t
JOIN statuses s ON s.id = t.status_id
JOIN lists l ON l.id = t.list_id
LEFT JOIN users cu ON cu.id = t.created_by
LEFT JOIN users uu ON uu.id = t.updated_by";

pub(crate) const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";
const POSITION_STEP: f64 = 1024.0;

pub(crate) const DEFAULT_STATUSES: [(&str, &str, bool); 3] = [
    ("Por hacer", "#94a3b8", false),
    ("En progreso", "#3b82f6", false),
    ("Hecho", "#22c55e", true),
];

#[derive(Clone)]
pub struct Db {
    pub(crate) pool: SqlitePool,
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

    // ---------- Control de acceso ----------

    pub async fn member_role(&self, user_id: i64, space_id: i64) -> Result<Option<Role>> {
        let role: Option<String> =
            sqlx::query_scalar("SELECT role FROM space_members WHERE space_id = ? AND user_id = ?")
                .bind(space_id)
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(role.as_deref().and_then(Role::parse))
    }

    /// El usuario debe ser miembro del espacio. Si no, "no encontrado" (no se revela que existe).
    async fn require_space(&self, a: &Actor, space_id: i64) -> Result<Role> {
        self.member_role(a.user_id, space_id)
            .await?
            .ok_or_else(|| Error::NotFound(format!("espacio {space_id}")))
    }

    async fn require_owner(&self, a: &Actor, space_id: i64) -> Result<()> {
        match self.require_space(a, space_id).await? {
            Role::Owner => Ok(()),
            Role::Editor => Err(Error::Forbidden(
                "solo los propietarios del espacio pueden hacer esto".into(),
            )),
        }
    }

    async fn list_raw(&self, id: i64) -> Result<List> {
        sqlx::query_as("SELECT * FROM lists WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("lista {id}")))
    }

    async fn require_list(&self, a: &Actor, id: i64) -> Result<List> {
        let list = self.list_raw(id).await?;
        self.require_space(a, list.space_id)
            .await
            .map_err(|_| Error::NotFound(format!("lista {id}")))?;
        Ok(list)
    }

    async fn task_raw(&self, id: i64) -> Result<Task> {
        let row: Option<TaskRow> = sqlx::query_as(&format!("{TASK_SELECT} WHERE t.id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(Task::from)
            .ok_or_else(|| Error::NotFound(format!("tarea {id}")))
    }

    // ---------- Espacios ----------

    /// Espacios del usuario, con sus listas y estados.
    pub async fn tree(&self, a: &Actor) -> Result<Vec<SpaceTree>> {
        let spaces: Vec<Space> = sqlx::query_as(
            "SELECT s.* FROM spaces s JOIN space_members m ON m.space_id = s.id
             WHERE m.user_id = ? ORDER BY s.position, s.id",
        )
        .bind(a.user_id)
        .fetch_all(&self.pool)
        .await?;
        let roles: Vec<(i64, String)> =
            sqlx::query_as("SELECT space_id, role FROM space_members WHERE user_id = ?")
                .bind(a.user_id)
                .fetch_all(&self.pool)
                .await?;
        let lists: Vec<List> = sqlx::query_as(
            "SELECT l.* FROM lists l JOIN space_members m ON m.space_id = l.space_id
             WHERE m.user_id = ? ORDER BY l.position, l.id",
        )
        .bind(a.user_id)
        .fetch_all(&self.pool)
        .await?;
        let statuses: Vec<Status> = sqlx::query_as(
            "SELECT st.* FROM statuses st JOIN lists l ON l.id = st.list_id
             JOIN space_members m ON m.space_id = l.space_id
             WHERE m.user_id = ? ORDER BY st.position, st.id",
        )
        .bind(a.user_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(spaces
            .into_iter()
            .map(|space| {
                let role = roles
                    .iter()
                    .find(|(sid, _)| *sid == space.id)
                    .and_then(|(_, r)| Role::parse(r))
                    .unwrap_or(Role::Editor);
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
                SpaceTree { space, role, lists }
            })
            .collect())
    }

    pub async fn get_space(&self, a: &Actor, id: i64) -> Result<Space> {
        self.require_space(a, id).await?;
        sqlx::query_as("SELECT * FROM spaces WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("espacio {id}")))
    }

    /// Crea un espacio; quien lo crea queda como propietario.
    pub async fn create_space(&self, a: &Actor, new: NewSpace) -> Result<Space> {
        let name = required_name(&new.name)?;
        let color = new.color.unwrap_or_else(|| "#14b8a6".into());
        let mut tx = self.pool.begin().await?;
        let space: Space = sqlx::query_as(
            "INSERT INTO spaces (name, color, position)
             VALUES (?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM spaces))
             RETURNING *",
        )
        .bind(name)
        .bind(color)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO space_members (space_id, user_id, role) VALUES (?, ?, 'owner')")
            .bind(space.id)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(space)
    }

    pub async fn update_space(&self, a: &Actor, id: i64, patch: SpacePatch) -> Result<Space> {
        let cur = self.get_space(a, id).await?;
        let name = match patch.name {
            Some(n) => required_name(&n)?,
            None => cur.name,
        };
        Ok(sqlx::query_as(
            "UPDATE spaces SET name = ?, color = ?, position = ?, agent_instructions = ?
             WHERE id = ? RETURNING *",
        )
        .bind(name)
        .bind(patch.color.unwrap_or(cur.color))
        .bind(patch.position.unwrap_or(cur.position))
        .bind(
            patch
                .agent_instructions
                .map(|s| s.trim().to_string())
                .unwrap_or(cur.agent_instructions),
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await?)
    }

    /// Solo los propietarios pueden eliminar un espacio.
    pub async fn delete_space(&self, a: &Actor, id: i64) -> Result<()> {
        self.require_owner(a, id).await?;
        sqlx::query("DELETE FROM spaces WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ---------- Listas ----------

    pub async fn get_list(&self, a: &Actor, id: i64) -> Result<List> {
        self.require_list(a, id).await
    }

    /// Crea la lista con los estados por defecto.
    pub async fn create_list(&self, a: &Actor, new: NewList) -> Result<ListTree> {
        let name = required_name(&new.name)?;
        self.require_space(a, new.space_id).await?;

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

    pub async fn update_list(&self, a: &Actor, id: i64, patch: ListPatch) -> Result<List> {
        let cur = self.require_list(a, id).await?;
        let name = match patch.name {
            Some(n) => required_name(&n)?,
            None => cur.name,
        };
        if let Some(space_id) = patch.space_id {
            self.require_space(a, space_id).await?;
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

    pub async fn delete_list(&self, a: &Actor, id: i64) -> Result<()> {
        self.require_list(a, id).await?;
        sqlx::query("DELETE FROM lists WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ---------- Estados ----------

    pub async fn statuses(&self, a: &Actor, list_id: i64) -> Result<Vec<Status>> {
        self.require_list(a, list_id).await?;
        self.statuses_raw(list_id).await
    }

    async fn statuses_raw(&self, list_id: i64) -> Result<Vec<Status>> {
        Ok(
            sqlx::query_as("SELECT * FROM statuses WHERE list_id = ? ORDER BY position, id")
                .bind(list_id)
                .fetch_all(&self.pool)
                .await?,
        )
    }

    async fn require_status(&self, a: &Actor, id: i64) -> Result<Status> {
        let status: Status = sqlx::query_as("SELECT * FROM statuses WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("estado {id}")))?;
        self.require_list(a, status.list_id)
            .await
            .map_err(|_| Error::NotFound(format!("estado {id}")))?;
        Ok(status)
    }

    /// Busca un estado por nombre (sin distinguir mayúsculas).
    pub async fn find_status(&self, a: &Actor, list_id: i64, name: &str) -> Result<Option<Status>> {
        let wanted = name.trim().to_lowercase();
        Ok(self
            .statuses(a, list_id)
            .await?
            .into_iter()
            .find(|s| s.name.to_lowercase() == wanted))
    }

    pub async fn create_status(&self, a: &Actor, list_id: i64, new: NewStatus) -> Result<Status> {
        let name = required_name(&new.name)?;
        self.require_list(a, list_id).await?;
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

    pub async fn update_status(&self, a: &Actor, id: i64, patch: StatusPatch) -> Result<Status> {
        let cur = self.require_status(a, id).await?;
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
    pub async fn delete_status(&self, a: &Actor, id: i64) -> Result<()> {
        let status = self.require_status(a, id).await?;
        let target = self
            .statuses_raw(status.list_id)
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

    /// Tareas de los espacios del usuario que cumplen el filtro.
    pub async fn list_tasks(&self, a: &Actor, f: TaskFilter) -> Result<Vec<Task>> {
        let mut qb = QueryBuilder::<Sqlite>::new(TASK_SELECT);
        qb.push(" WHERE l.space_id IN (SELECT space_id FROM space_members WHERE user_id = ")
            .push_bind(a.user_id)
            .push(")");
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

    pub async fn get_task(&self, a: &Actor, id: i64) -> Result<Task> {
        let task = self.task_raw(id).await?;
        self.require_space(a, task.space_id)
            .await
            .map_err(|_| Error::NotFound(format!("tarea {id}")))?;
        Ok(task)
    }

    pub async fn task_detail(&self, a: &Actor, id: i64) -> Result<TaskDetail> {
        let task = self.get_task(a, id).await?;
        let subtasks = self
            .list_tasks(
                a,
                TaskFilter {
                    parent_id: Some(id),
                    ..Default::default()
                },
            )
            .await?;
        let comments = self.comments_raw(id).await?;
        let statuses = self.statuses_raw(task.list_id).await?;
        Ok(TaskDetail {
            task,
            subtasks,
            comments,
            statuses,
        })
    }

    pub async fn create_task(&self, a: &Actor, new: NewTask) -> Result<Task> {
        let title = required_name(&new.title)?;

        let list_id = match (new.parent_id, new.list_id) {
            (Some(parent_id), list_id) => {
                let parent = self.get_task(a, parent_id).await?;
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
        self.require_list(a, list_id).await?;

        let status_id = self.resolve_status(list_id, new.status_id).await?;
        let priority = validate_priority(new.priority.unwrap_or(PRIORITY_NONE))?;
        let due_date = validate_date(new.due_date)?;
        let tags = normalize_tags(new.tags.unwrap_or_default());
        let position = self.next_position(status_id).await?;

        let id: i64 = sqlx::query_scalar(
            "INSERT INTO tasks (list_id, parent_id, status_id, title, description, priority, due_date,
                                tags, position, created_by, updated_by, created_via, updated_via)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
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
        .bind(a.user_id)
        .bind(a.user_id)
        .bind(&a.via)
        .bind(&a.via)
        .fetch_one(&self.pool)
        .await?;

        self.task_raw(id).await
    }

    pub async fn update_task(&self, a: &Actor, id: i64, patch: TaskPatch) -> Result<Task> {
        let cur = self.get_task(a, id).await?;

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
            self.require_list(a, list_id).await?;
            parent_id = None;
            match patch.status_id {
                Some(s) => self.resolve_status(list_id, Some(s)).await?,
                None => match self.find_status_raw(list_id, &cur.status_name).await? {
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
                    let parent = self.get_task(a, p).await?;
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
                 tags = ?, position = ?, list_id = ?, parent_id = ?, updated_by = ?, updated_via = ?,
                 updated_at = {NOW}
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
        .bind(a.user_id)
        .bind(&a.via)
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
                     updated_by = ?4, updated_via = ?5, updated_at = {NOW}
                 WHERE id IN (SELECT id FROM d)"
            ))
            .bind(id)
            .bind(list_id)
            .bind(first_status)
            .bind(a.user_id)
            .bind(&a.via)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;

        self.task_raw(id).await
    }

    /// Marca la tarea como terminada (primer estado "hecho" de su lista).
    pub async fn complete_task(&self, a: &Actor, id: i64) -> Result<Task> {
        let task = self.get_task(a, id).await?;
        let statuses = self.statuses_raw(task.list_id).await?;
        let done = statuses
            .iter()
            .find(|s| s.is_done)
            .or(statuses.last())
            .ok_or_else(|| Error::Invalid("la lista no tiene estados".into()))?;
        self.update_task(
            a,
            id,
            TaskPatch {
                status_id: Some(done.id),
                ..Default::default()
            },
        )
        .await
    }

    pub async fn delete_task(&self, a: &Actor, id: i64) -> Result<()> {
        self.get_task(a, id).await?;
        sqlx::query("DELETE FROM tasks WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ---------- Comentarios ----------

    pub async fn comments(&self, a: &Actor, task_id: i64) -> Result<Vec<Comment>> {
        self.get_task(a, task_id).await?;
        self.comments_raw(task_id).await
    }

    async fn comments_raw(&self, task_id: i64) -> Result<Vec<Comment>> {
        Ok(sqlx::query_as(
            "SELECT id, task_id, author, user_id, via, body, created_at
             FROM comments WHERE task_id = ? ORDER BY id",
        )
        .bind(task_id)
        .fetch_all(&self.pool)
        .await?)
    }

    /// Comentario firmado por el usuario (y el agente, si lo hay).
    pub async fn add_comment(&self, a: &Actor, task_id: i64, new: NewComment) -> Result<Comment> {
        let body = new.body.trim();
        if body.is_empty() {
            return Err(Error::Invalid("el comentario está vacío".into()));
        }
        self.get_task(a, task_id).await?;
        let author: String = sqlx::query_scalar("SELECT name FROM users WHERE id = ?")
            .bind(a.user_id)
            .fetch_optional(&self.pool)
            .await?
            .unwrap_or_else(|| "?".into());
        Ok(sqlx::query_as(
            "INSERT INTO comments (task_id, author, user_id, via, body) VALUES (?, ?, ?, ?, ?)
             RETURNING id, task_id, author, user_id, via, body, created_at",
        )
        .bind(task_id)
        .bind(author)
        .bind(a.user_id)
        .bind(&a.via)
        .bind(body)
        .fetch_one(&self.pool)
        .await?)
    }

    // ---------- Copias de seguridad ----------

    /// Copia consistente de toda la base de datos en `path` (no debe existir).
    pub async fn backup_to(&self, path: &Path) -> Result<()> {
        let target = path
            .to_str()
            .ok_or_else(|| Error::Invalid("ruta de copia no válida".into()))?;
        if path.exists() {
            return Err(Error::Invalid(format!("{} ya existe", path.display())));
        }
        // VACUUM INTO no admite el parámetro enlazado: la ruta va como literal escapado.
        let literal = target.replace('\'', "''");
        sqlx::query(&format!("VACUUM INTO '{literal}'"))
            .execute(&self.pool)
            .await?;
        if !path.exists() {
            return Err(Error::Internal("la copia de seguridad no se escribió".into()));
        }
        Ok(())
    }

    // ---------- Auxiliares ----------

    async fn find_status_raw(&self, list_id: i64, name: &str) -> Result<Option<Status>> {
        let wanted = name.trim().to_lowercase();
        Ok(self
            .statuses_raw(list_id)
            .await?
            .into_iter()
            .find(|s| s.name.to_lowercase() == wanted))
    }

    /// Devuelve el estado indicado (si pertenece a la lista) o el primero de la lista.
    async fn resolve_status(&self, list_id: i64, status_id: Option<i64>) -> Result<i64> {
        let statuses = self.statuses_raw(list_id).await?;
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

pub(crate) fn required_name(s: &str) -> Result<String> {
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

    async fn setup() -> (Db, Actor) {
        let db = Db::open_in_memory().await.unwrap();
        let user = db
            .create_user(NewUser {
                username: "yo".into(),
                name: "Yo".into(),
                password: "contraseña-segura".into(),
            })
            .await
            .unwrap();
        (db, Actor::user(user.id))
    }

    #[tokio::test]
    async fn flujo_basico() {
        let (db, a) = setup().await;
        let tree = db.tree(&a).await.unwrap();
        assert_eq!(tree.len(), 1, "el primer usuario recibe el espacio inicial");
        assert_eq!(tree[0].role, Role::Owner);

        let space = db
            .create_space(&a, NewSpace { name: "Trabajo".into(), color: None })
            .await
            .unwrap();
        let list = db
            .create_list(&a, NewList { space_id: space.id, name: "Sprint".into() })
            .await
            .unwrap();
        assert_eq!(list.statuses.len(), 3);

        let task = db
            .create_task(
                &a,
                NewTask {
                    list_id: Some(list.list.id),
                    title: "Escribir API".into(),
                    priority: Some(2),
                    due_date: Some("2026-12-31".into()),
                    tags: Some(vec!["rust".into(), "Rust".into(), " api ".into()]),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(task.status_name, "Por hacer");
        assert_eq!(task.tags, vec!["rust", "api"]);
        assert_eq!(task.created_by_name.as_deref(), Some("Yo"));
        assert_eq!(task.created_via, None);

        let sub = db
            .create_task(
                &a,
                NewTask {
                    parent_id: Some(task.id),
                    title: "Rutas".into(),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(sub.list_id, list.list.id);
        assert_eq!(db.get_task(&a, task.id).await.unwrap().subtask_count, 1);

        // Ciclo prohibido
        let err = db
            .update_task(&a, task.id, TaskPatch { parent_id: Some(Some(sub.id)), ..Default::default() })
            .await;
        assert!(matches!(err, Err(Error::Invalid(_))));

        // Un agente la completa: queda registrado
        let agent = Actor::via(a.user_id, "Claude Code");
        let done = db.complete_task(&agent, task.id).await.unwrap();
        assert!(done.is_done);
        assert_eq!(done.updated_via.as_deref(), Some("Claude Code"));
        assert_eq!(done.created_via, None);

        // Mover a otra lista arrastra las subtareas y mapea estados por nombre
        let moved = db
            .update_task(&a, task.id, TaskPatch { list_id: Some(1), ..Default::default() })
            .await
            .unwrap();
        assert_eq!(moved.list_id, 1);
        assert_eq!(moved.status_name, "Hecho");
        assert_eq!(db.get_task(&a, sub.id).await.unwrap().list_id, 1);

        let cleared = db
            .update_task(&a, task.id, TaskPatch { due_date: Some(None), ..Default::default() })
            .await
            .unwrap();
        assert_eq!(cleared.due_date, None);

        let c = db
            .add_comment(&agent, task.id, NewComment { body: "Hecho".into() })
            .await
            .unwrap();
        assert_eq!(c.author, "Yo");
        assert_eq!(c.via.as_deref(), Some("Claude Code"));
        let detail = db.task_detail(&a, task.id).await.unwrap();
        assert_eq!(detail.comments.len(), 1);
        assert_eq!(detail.subtasks.len(), 1);

        let rev_before = db.revision().await.unwrap();
        db.delete_task(&a, task.id).await.unwrap();
        assert!(db.revision().await.unwrap() > rev_before);
        assert!(matches!(db.get_task(&a, sub.id).await, Err(Error::NotFound(_))));
    }

    #[tokio::test]
    async fn borrar_estado_mueve_tareas() {
        let (db, a) = setup().await;
        let statuses = db.statuses(&a, 1).await.unwrap();
        let t = db
            .create_task(
                &a,
                NewTask {
                    list_id: Some(1),
                    title: "x".into(),
                    status_id: Some(statuses[1].id),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        db.delete_status(&a, statuses[1].id).await.unwrap();
        assert_eq!(db.get_task(&a, t.id).await.unwrap().status_id, statuses[0].id);
    }

    #[tokio::test]
    async fn cada_usuario_ve_solo_sus_espacios() {
        let (db, ana) = setup().await;
        let luis = db
            .create_user(NewUser {
                username: "luis".into(),
                name: "Luis".into(),
                password: "otra-contraseña".into(),
            })
            .await
            .unwrap();
        let luis = Actor::user(luis.id);

        let task = db
            .create_task(&ana, NewTask { list_id: Some(1), title: "Privada".into(), ..Default::default() })
            .await
            .unwrap();

        // Luis tiene su propio espacio, no el de Ana
        let tree = db.tree(&luis).await.unwrap();
        assert_eq!(tree.len(), 1);
        assert_ne!(tree[0].space.id, 1);
        assert!(db.list_tasks(&luis, TaskFilter::default()).await.unwrap().is_empty());

        // Todo lo de Ana es "no encontrado" para Luis
        assert!(matches!(db.get_task(&luis, task.id).await, Err(Error::NotFound(_))));
        assert!(matches!(db.get_list(&luis, 1).await, Err(Error::NotFound(_))));
        assert!(matches!(
            db.update_task(&luis, task.id, TaskPatch { title: Some("x".into()), ..Default::default() }).await,
            Err(Error::NotFound(_))
        ));
        assert!(matches!(
            db.create_task(&luis, NewTask { list_id: Some(1), title: "x".into(), ..Default::default() }).await,
            Err(Error::NotFound(_))
        ));
        assert!(matches!(db.delete_space(&luis, 1).await, Err(Error::NotFound(_))));

        // No puede mover su tarea a una lista de Ana
        let own_list = tree[0].lists[0].list.id;
        let mine = db
            .create_task(&luis, NewTask { list_id: Some(own_list), title: "Mía".into(), ..Default::default() })
            .await
            .unwrap();
        assert!(matches!(
            db.update_task(&luis, mine.id, TaskPatch { list_id: Some(1), ..Default::default() }).await,
            Err(Error::NotFound(_))
        ));
    }

    #[tokio::test]
    async fn copia_de_seguridad() {
        // VACUUM INTO necesita una base de datos en archivo (como en producción).
        let dir = std::env::temp_dir().join(format!("orbita-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("orbita.db")).await.unwrap();
        let user = db
            .create_user(NewUser { username: "yo".into(), name: "Yo".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        let a = Actor::user(user.id);
        db.create_task(&a, NewTask { list_id: Some(1), title: "Respaldada".into(), ..Default::default() })
            .await
            .unwrap();
        let file = dir.join("copia.db");
        db.backup_to(&file).await.unwrap();
        assert!(matches!(db.backup_to(&file).await, Err(Error::Invalid(_))), "no sobrescribe");

        let copy = Db::open(&file).await.unwrap();
        let tasks = copy.list_tasks(&a, TaskFilter::default()).await.unwrap();
        assert_eq!(tasks.len(), 1);
        assert_eq!(tasks[0].title, "Respaldada");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

