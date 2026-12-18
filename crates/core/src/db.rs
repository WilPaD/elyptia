use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{QueryBuilder, Sqlite, SqlitePool};

use crate::models::*;
use crate::permissions::Permission;
use crate::automations::AutomationEvent;
use crate::recurrence;
use crate::{Error, Result};

pub(crate) const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";

fn task_select() -> String {
    format!(
        "SELECT t.id, t.list_id, l.name AS list_name, l.space_id AS space_id, t.parent_id, t.status_id,
       s.name AS status_name, s.color AS status_color, s.is_done AS is_done,
       t.title, t.description, t.priority, t.start_date, t.due_date, t.recurrence, t.tags,
       t.sprint_id, t.points, t.completed_at, t.position,
       (SELECT COUNT(*) FROM tasks c WHERE c.parent_id = t.id) AS subtask_count,
       (SELECT COUNT(*) FROM task_dependencies d
          JOIN tasks bt ON bt.id = d.depends_on JOIN statuses bs ON bs.id = bt.status_id
          WHERE d.task_id = t.id AND bs.is_done = 0) AS blocked_by_open,
       (SELECT CAST(COALESCE(SUM(ROUND((julianday(COALESCE(e.ended_at, {NOW})) - julianday(e.started_at)) * 86400)), 0) AS INTEGER)
          FROM time_entries e WHERE e.task_id = t.id) AS time_spent,
       t.created_at, t.updated_at,
       cu.name AS created_by_name, uu.name AS updated_by_name, t.created_via, t.updated_via
FROM tasks t
JOIN statuses s ON s.id = t.status_id
JOIN lists l ON l.id = t.list_id
LEFT JOIN users cu ON cu.id = t.created_by
LEFT JOIN users uu ON uu.id = t.updated_by"
    )
}

const POSITION_STEP: f64 = 1024.0;

pub(crate) const DEFAULT_STATUSES: [(&str, &str, bool); 3] = [
    ("Por hacer", "#94a3b8", false),
    ("En progreso", "#3b82f6", false),
    ("Hecho", "#22c55e", true),
];

#[derive(Clone)]
pub struct Db {
    pub(crate) pool: SqlitePool,
    /// Docs abiertos para edición colaborativa.
    pub(crate) live: crate::collab::LiveRegistry,
}

impl Db {
    /// Ruta por defecto: `$ELYPTIA_DB` o `~/.local/share/elyptia/elyptia.db`. Si solo existe la
    /// carpeta del nombre anterior del proyecto (`~/.local/share/orbita`), antes la renombra.
    pub fn default_path() -> PathBuf {
        if let Ok(p) = std::env::var("ELYPTIA_DB") {
            if !p.trim().is_empty() {
                return PathBuf::from(p);
            }
        }
        let data = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
        let dir = data.join("elyptia");
        if let Err(e) = crate::migrate_legacy_dir(&data.join("orbita"), &dir) {
            eprintln!("no se pudieron mover los datos de ~/.local/share/orbita: {e}");
        }
        dir.join("elyptia.db")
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
        Ok(Self { pool, live: Default::default() })
    }

    /// Número que cambia con cada modificación de datos.
    pub async fn revision(&self) -> Result<i64> {
        Ok(sqlx::query_scalar("SELECT rev FROM meta WHERE id = 1")
            .fetch_one(&self.pool)
            .await?)
    }

    // ---------- Workspaces ----------

    /// Workspaces a los que pertenece el usuario, ordenados por id.
    pub async fn workspaces(&self, user_id: i64) -> Result<Vec<Workspace>> {
        Ok(sqlx::query_as(
            "SELECT w.* FROM workspaces w
             JOIN workspace_members m ON m.workspace_id = w.id
             WHERE m.user_id = ? ORDER BY w.id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn workspace_role(&self, user_id: i64, workspace_id: i64) -> Result<Option<WorkspaceRole>> {
        let role: Option<String> = sqlx::query_scalar(
            "SELECT role FROM workspace_members WHERE workspace_id = ? AND user_id = ?",
        )
        .bind(workspace_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(role.as_deref().and_then(WorkspaceRole::parse))
    }

    /// Workspaces del usuario con su rol y permisos efectivos (para el selector y la API).
    pub async fn workspace_list(&self, user_id: i64) -> Result<Vec<WorkspaceInfo>> {
        let rows: Vec<(i64, String, String, String, String)> = sqlx::query_as(
            "SELECT w.id, w.name, w.color, w.created_at, m.role
             FROM workspaces w JOIN workspace_members m ON m.workspace_id = w.id
             WHERE m.user_id = ? ORDER BY w.id",
        )
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?;
        let mut out = Vec::with_capacity(rows.len());
        for (id, name, color, created_at, role) in rows {
            let role_enum = WorkspaceRole::parse(&role).unwrap_or(WorkspaceRole::Member);
            let permissions = self.effective_permissions(user_id, id, role_enum).await?;
            out.push(WorkspaceInfo { id, name, color, created_at, role, permissions });
        }
        Ok(out)
    }

    /// Workspace a usar en una petición: el pedido (si es miembro) o el primero del usuario.
    pub async fn resolve_workspace(&self, user_id: i64, requested: Option<i64>) -> Result<i64> {
        match requested {
            Some(id) => {
                if self.workspace_role(user_id, id).await?.is_none() {
                    return Err(Error::NotFound(format!("workspace {id}")));
                }
                Ok(id)
            }
            None => sqlx::query_scalar(
                "SELECT workspace_id FROM workspace_members WHERE user_id = ? ORDER BY workspace_id LIMIT 1",
            )
            .bind(user_id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound("workspace".into())),
        }
    }

    /// Crea un workspace con un espacio inicial «Personal» listo para usar. Quien lo crea es owner.
    pub async fn create_workspace(&self, a: &Actor, new: NewWorkspace) -> Result<WorkspaceInfo> {
        if a.scope.is_limited() {
            return Err(Error::Forbidden("un token con límites no puede crear workspaces".into()));
        }
        let name = required_name(&new.name)?;
        let color = new.color.unwrap_or_else(|| "#14b8a6".into());
        let mut tx = self.pool.begin().await?;
        let ws: Workspace = sqlx::query_as(
            "INSERT INTO workspaces (name, color) VALUES (?, ?) RETURNING *",
        )
        .bind(&name)
        .bind(&color)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO workspace_members (workspace_id, user_id, role) VALUES (?, ?, 'owner')")
            .bind(ws.id)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await?;
        let space: Space = sqlx::query_as(
            "INSERT INTO spaces (workspace_id, name, color, position) VALUES (?, 'Personal', ?, 1) RETURNING *",
        )
        .bind(ws.id)
        .bind(&color)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO space_members (space_id, user_id, role) VALUES (?, ?, 'owner')")
            .bind(space.id)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await?;
        let list_id: i64 = sqlx::query_scalar(
            "INSERT INTO lists (space_id, name, position) VALUES (?, 'Tareas', 1) RETURNING id",
        )
        .bind(space.id)
        .fetch_one(&mut *tx)
        .await?;
        for (i, (status_name, status_color, done)) in DEFAULT_STATUSES.iter().enumerate() {
            sqlx::query("INSERT INTO statuses (list_id, name, color, position, is_done) VALUES (?, ?, ?, ?, ?)")
                .bind(list_id)
                .bind(status_name)
                .bind(status_color)
                .bind((i + 1) as f64)
                .bind(done)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        let permissions = self.effective_permissions(a.user_id, ws.id, WorkspaceRole::Owner).await?;
        Ok(WorkspaceInfo { id: ws.id, name: ws.name, color: ws.color, created_at: ws.created_at, role: "owner".into(), permissions })
    }

    /// Renombra o cambia el color de un workspace (permiso workspace.manage).
    pub async fn update_workspace(&self, a: &Actor, id: i64, patch: WorkspacePatch) -> Result<WorkspaceInfo> {
        self.require_permission(a, id, Permission::WorkspaceManage).await?;
        let role = self
            .workspace_role(a.user_id, id)
            .await?
            .ok_or_else(|| Error::NotFound(format!("workspace {id}")))?;
        let cur: Workspace = sqlx::query_as("SELECT * FROM workspaces WHERE id = ?")
            .bind(id)
            .fetch_one(&self.pool)
            .await?;
        let name = match patch.name {
            Some(n) => required_name(&n)?,
            None => cur.name,
        };
        let color = patch.color.unwrap_or(cur.color);
        let ws: Workspace = sqlx::query_as(
            "UPDATE workspaces SET name = ?, color = ? WHERE id = ? RETURNING *",
        )
        .bind(&name)
        .bind(&color)
        .bind(id)
        .fetch_one(&self.pool)
        .await?;
        let permissions = self.effective_permissions(a.user_id, id, role).await?;
        Ok(WorkspaceInfo { id: ws.id, name: ws.name, color: ws.color, created_at: ws.created_at, role: role.as_str().into(), permissions })
    }

    /// Elimina un workspace (solo su propietario y si le queda otro workspace). Borra sus espacios
    /// y todos sus datos en cascada.
    pub async fn delete_workspace(&self, a: &Actor, id: i64) -> Result<()> {
        let role = self
            .workspace_role(a.user_id, id)
            .await?
            .ok_or_else(|| Error::NotFound(format!("workspace {id}")))?;
        if role != WorkspaceRole::Owner {
            return Err(Error::Forbidden("solo un propietario puede eliminar el espacio de trabajo".into()));
        }
        let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM workspace_members WHERE user_id = ?")
            .bind(a.user_id)
            .fetch_one(&self.pool)
            .await?;
        if total <= 1 {
            return Err(Error::Invalid("no puedes eliminar tu único espacio de trabajo".into()));
        }
        let mut tx = self.pool.begin().await?;
        // spaces.workspace_id no tiene FK (SQLite no permite añadirla con ALTER), así que se borran
        // los espacios primero; sus tablas hijas caen en cascada.
        sqlx::query("DELETE FROM spaces WHERE workspace_id = ?").bind(id).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM workspaces WHERE id = ?").bind(id).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(())
    }

    // ---------- Control de acceso ----------

    pub async fn member_role(&self, user_id: i64, space_id: i64) -> Result<Option<Role>> {
        let role: Option<String> =
            sqlx::query_scalar("SELECT role FROM effective_space_members WHERE space_id = ? AND user_id = ?")
                .bind(space_id)
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(role.as_deref().and_then(Role::parse))
    }

    /// El usuario debe ser miembro del espacio. Si no, "no encontrado" (no se revela que existe).
    pub(crate) async fn require_space(&self, a: &Actor, space_id: i64) -> Result<Role> {
        // Un token limitado a otros espacios no ve este (igual que si no fuera miembro).
        if !a.scope.allows_space(space_id) {
            return Err(Error::NotFound(format!("espacio {space_id}")));
        }
        if let Some(ws) = a.workspace_id {
            let ok: Option<i64> = sqlx::query_scalar(
                "SELECT 1 FROM spaces s JOIN workspace_members w ON w.workspace_id = s.workspace_id AND w.user_id = ?
                 WHERE s.id = ? AND s.workspace_id = ?",
            )
            .bind(a.user_id)
            .bind(space_id)
            .bind(ws)
            .fetch_optional(&self.pool)
            .await?;
            if ok.is_none() {
                return Err(Error::NotFound(format!("espacio {space_id}")));
            }
        }
        self.member_role(a.user_id, space_id)
            .await?
            .ok_or_else(|| Error::NotFound(format!("espacio {space_id}")))
    }

    pub(crate) async fn require_owner(&self, a: &Actor, space_id: i64) -> Result<()> {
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

    pub(crate) async fn task_raw(&self, id: i64) -> Result<Task> {
        let row: Option<TaskRow> = sqlx::query_as(&format!("{} WHERE t.id = ?", task_select()))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        let mut tasks: Vec<Task> = row.into_iter().map(Task::from).collect();
        self.hydrate(&mut tasks).await?;
        tasks.pop().ok_or_else(|| Error::NotFound(format!("tarea {id}")))
    }

    /// Añade responsables y valores de campos a las tareas.
    async fn hydrate(&self, tasks: &mut [Task]) -> Result<()> {
        if tasks.is_empty() {
            return Ok(());
        }
        let index: HashMap<i64, usize> = tasks.iter().enumerate().map(|(i, t)| (t.id, i)).collect();
        let ids: Vec<i64> = tasks.iter().map(|t| t.id).collect();
        for chunk in ids.chunks(500) {
            let mut qb = QueryBuilder::<Sqlite>::new(
                "SELECT a.task_id, u.id, u.username, u.name FROM task_assignees a
                 JOIN users u ON u.id = a.user_id WHERE a.task_id IN (",
            );
            let mut sep = qb.separated(", ");
            for id in chunk {
                sep.push_bind(*id);
            }
            qb.push(") ORDER BY u.name");
            let rows: Vec<(i64, i64, String, String)> = qb.build_query_as().fetch_all(&self.pool).await?;
            for (task_id, id, username, name) in rows {
                if let Some(&i) = index.get(&task_id) {
                    tasks[i].assignees.push(UserRef { id, username, name });
                }
            }

            let mut qb = QueryBuilder::<Sqlite>::new(
                "SELECT task_id, field_id, value FROM task_field_values WHERE task_id IN (",
            );
            let mut sep = qb.separated(", ");
            for id in chunk {
                sep.push_bind(*id);
            }
            qb.push(")");
            let rows: Vec<(i64, i64, String)> = qb.build_query_as().fetch_all(&self.pool).await?;
            for (task_id, field_id, value) in rows {
                if let Some(&i) = index.get(&task_id) {
                    if let Ok(v) = serde_json::from_str::<Value>(&value) {
                        tasks[i].fields.insert(field_id.to_string(), v);
                    }
                }
            }
        }
        Ok(())
    }

    // ---------- Espacios ----------

    /// Espacios del usuario, con carpetas, listas, estados, campos y miembros.
    pub async fn tree(&self, a: &Actor) -> Result<Vec<SpaceTree>> {
        let only = a.scope.space_sql("m.space_id");
        let ws_only = a.workspace_id_sql("s.workspace_id");
        let spaces: Vec<Space> = sqlx::query_as(&format!(
            "SELECT s.* FROM spaces s JOIN effective_space_members m ON m.space_id = s.id
             WHERE m.user_id = ?{only}{ws_only} ORDER BY s.position, s.id"
        ))
        .bind(a.user_id)
        .fetch_all(&self.pool)
        .await?;
        let roles: Vec<(i64, String)> =
            sqlx::query_as("SELECT space_id, role FROM effective_space_members WHERE user_id = ?")
                .bind(a.user_id)
                .fetch_all(&self.pool)
                .await?;
        let lists: Vec<List> = sqlx::query_as(&format!(
            "SELECT l.* FROM lists l JOIN effective_space_members m ON m.space_id = l.space_id
             WHERE m.user_id = ?{only} ORDER BY l.position, l.id"
        ))
        .bind(a.user_id)
        .fetch_all(&self.pool)
        .await?;
        let statuses: Vec<Status> = sqlx::query_as(&format!(
            "SELECT st.* FROM statuses st JOIN lists l ON l.id = st.list_id
             JOIN effective_space_members m ON m.space_id = l.space_id
             WHERE m.user_id = ?{only} ORDER BY st.position, st.id"
        ))
        .bind(a.user_id)
        .fetch_all(&self.pool)
        .await?;

        let mut out = Vec::new();
        for space in spaces {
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
                    statuses: statuses.iter().filter(|s| s.list_id == l.id).cloned().collect(),
                })
                .collect();
            let folders = self.folders_raw(space.id).await?;
            let fields = self.fields_raw(space.id).await?;
            let members = self.members_raw(space.id).await?;
            out.push(SpaceTree { space, role, folders, lists, fields, members });
        }
        Ok(out)
    }

    pub(crate) async fn members_raw(&self, space_id: i64) -> Result<Vec<Member>> {
        Ok(sqlx::query_as(
            "SELECT u.id, u.username, u.name, m.role, u.can_login FROM space_members m JOIN users u ON u.id = m.user_id
             WHERE m.space_id = ? ORDER BY u.name",
        )
        .bind(space_id)
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn members(&self, a: &Actor, space_id: i64) -> Result<Vec<Member>> {
        self.require_space(a, space_id).await?;
        self.members_raw(space_id).await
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
        if a.scope.spaces.is_some() {
            return Err(Error::Forbidden("este token está limitado a ciertos espacios y no puede crear otros".into()));
        }
        let name = required_name(&new.name)?;
        let color = new.color.unwrap_or_else(|| "#14b8a6".into());
        let workspace_id = a.workspace_id.unwrap_or(1);
        self.require_permission(a, workspace_id, Permission::SpacesCreate).await?;
        let mut tx = self.pool.begin().await?;
        let space: Space = sqlx::query_as(
            "INSERT INTO spaces (workspace_id, name, color, position)
             VALUES (?, ?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM spaces WHERE workspace_id = ?))
             RETURNING *",
        )
        .bind(workspace_id)
        .bind(name)
        .bind(color)
        .bind(workspace_id)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO space_members (space_id, user_id, role) VALUES (?, ?, 'owner')")
            .bind(space.id)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await?;
        // Quien crea el espacio pertenece también a su workspace (sin duplicar si ya lo era).
        sqlx::query(
            "INSERT OR IGNORE INTO workspace_members (workspace_id, user_id, role)
             VALUES (?, ?, CASE WHEN EXISTS
                 (SELECT 1 FROM workspace_members WHERE workspace_id = ? AND role = 'owner')
                 THEN 'member' ELSE 'owner' END)",
        )
        .bind(space.workspace_id)
        .bind(a.user_id)
        .bind(space.workspace_id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(space)
    }

    pub async fn update_space(&self, a: &Actor, id: i64, patch: SpacePatch) -> Result<Space> {
        let cur = self.get_space(a, id).await?;
        self.require_owner(a, id).await?;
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

    /// La carpeta debe existir, ser accesible y estar en el espacio indicado.
    async fn check_folder(&self, a: &Actor, folder_id: i64, space_id: i64) -> Result<()> {
        let folder = self.require_folder(a, folder_id).await?;
        if folder.space_id != space_id {
            return Err(Error::Invalid("la carpeta es de otro espacio".into()));
        }
        Ok(())
    }

    /// Crea la lista con los estados por defecto.
    pub async fn create_list(&self, a: &Actor, new: NewList) -> Result<ListTree> {
        let name = required_name(&new.name)?;
        self.require_space(a, new.space_id).await?;
        if let Some(fid) = new.folder_id {
            self.check_folder(a, fid, new.space_id).await?;
        }

        let mut tx = self.pool.begin().await?;
        let list: List = sqlx::query_as(
            "INSERT INTO lists (space_id, folder_id, name, position)
             VALUES (?, ?, ?, (SELECT COALESCE(MAX(position), 0) + 1 FROM lists WHERE space_id = ?))
             RETURNING *",
        )
        .bind(new.space_id)
        .bind(new.folder_id)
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
        let space_id = patch.space_id.unwrap_or(cur.space_id);
        if space_id != cur.space_id {
            self.require_space(a, space_id).await?;
        }
        let folder_id = match patch.folder_id {
            Some(Some(fid)) => {
                self.check_folder(a, fid, space_id).await?;
                Some(fid)
            }
            Some(None) => None,
            // Al cambiar de espacio, sale de su carpeta.
            None if space_id != cur.space_id => None,
            None => cur.folder_id,
        };
        // Los campos propios de la lista viajan con ella a otro espacio.
        if space_id != cur.space_id {
            sqlx::query("UPDATE custom_fields SET space_id = ? WHERE list_id = ?").bind(space_id).bind(id).execute(&self.pool).await?;
        }
        Ok(sqlx::query_as(
            "UPDATE lists SET name = ?, position = ?, space_id = ?, folder_id = ? WHERE id = ? RETURNING *",
        )
        .bind(name)
        .bind(patch.position.unwrap_or(cur.position))
        .bind(space_id)
        .bind(folder_id)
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
        let select = task_select();
        let mut qb = QueryBuilder::<Sqlite>::new(&select);
        qb.push(" WHERE l.space_id IN (SELECT space_id FROM effective_space_members WHERE user_id = ")
            .push_bind(a.user_id)
            .push(")")
            .push(a.scope.space_sql("l.space_id"))
            .push(a.workspace_space_sql("l.space_id"));
        if let Some(v) = f.list_id {
            qb.push(" AND t.list_id = ").push_bind(v);
        }
        if let Some(v) = f.folder_id {
            qb.push(" AND l.folder_id = ").push_bind(v);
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
        if let Some(v) = f.sprint_id {
            qb.push(" AND t.sprint_id = ").push_bind(v);
        }
        if let Some(v) = f.assignee_id {
            qb.push(" AND EXISTS (SELECT 1 FROM task_assignees ta WHERE ta.task_id = t.id AND ta.user_id = ")
                .push_bind(v)
                .push(")");
        }
        if let Some(v) = f.due_from.as_deref().filter(|s| !s.is_empty()) {
            qb.push(" AND t.due_date >= ").push_bind(v.to_string());
        }
        if let Some(v) = f.due_to.as_deref().filter(|s| !s.is_empty()) {
            qb.push(" AND t.due_date <= ").push_bind(v.to_string());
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
        let mut tasks: Vec<Task> = rows.into_iter().map(Task::from).collect();
        self.hydrate(&mut tasks).await?;
        Ok(tasks)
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
        let (blocked_by, blocking) = self.dependencies_raw(id).await?;
        let time_entries = self.time_entries_raw(id).await?;
        let activity = self.task_activity_raw(id).await?;
        let mentioned_in = sqlx::query_as(
            "SELECT d.id, d.title FROM doc_mentions m JOIN docs d ON d.id = m.doc_id WHERE m.task_id = ? ORDER BY d.title",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        let reminders = self.task_reminders_raw(id, a.user_id).await?;
        Ok(TaskDetail {
            task,
            subtasks,
            comments,
            statuses,
            blocked_by,
            blocking,
            time_entries,
            activity,
            mentioned_in,
            reminders,
        })
    }

    /// Los responsables deben ser miembros del espacio. Sin repetidos.
    async fn resolve_assignees(&self, space_id: i64, ids: &[i64]) -> Result<Vec<i64>> {
        let mut out = Vec::new();
        for &id in ids {
            if self.member_role(id, space_id).await?.is_none() {
                return Err(Error::Invalid(format!("el usuario {id} no es miembro del espacio")));
            }
            if !out.contains(&id) {
                out.push(id);
            }
        }
        Ok(out)
    }

    async fn write_assignees(&self, task_id: i64, ids: &[i64]) -> Result<()> {
        sqlx::query("DELETE FROM task_assignees WHERE task_id = ?")
            .bind(task_id)
            .execute(&self.pool)
            .await?;
        for id in ids {
            sqlx::query("INSERT INTO task_assignees (task_id, user_id) VALUES (?, ?)")
                .bind(task_id)
                .bind(id)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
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
        let list = self.require_list(a, list_id).await?;

        let status_id = self.resolve_status(list_id, new.status_id).await?;
        let priority = validate_priority(new.priority.unwrap_or(PRIORITY_NONE))?;
        let start_date = validate_date(new.start_date)?;
        let due_date = validate_date(new.due_date)?;
        check_date_order(start_date.as_deref(), due_date.as_deref())?;
        let tags = normalize_tags(new.tags.unwrap_or_default());
        let assignees = self
            .resolve_assignees(list.space_id, new.assignees.as_deref().unwrap_or(&[]))
            .await?;
        let fields = match &new.fields {
            Some(map) => self.resolve_field_values(list.space_id, list.id, map).await?,
            None => Vec::new(),
        };
        if let Some(sid) = new.sprint_id {
            self.check_sprint(sid, list.space_id).await?;
        }
        let points = validate_points(new.points)?;
        let created_done: bool = sqlx::query_scalar("SELECT is_done FROM statuses WHERE id = ?")
            .bind(status_id)
            .fetch_one(&self.pool)
            .await?;
        let position = self.next_position(status_id).await?;

        let id: i64 = sqlx::query_scalar(&format!(
            "INSERT INTO tasks (list_id, parent_id, status_id, title, description, priority, start_date, due_date,
                                recurrence, tags, position, created_by, updated_by, created_via, updated_via,
                                sprint_id, points, completed_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, CASE WHEN ? THEN {NOW} END) RETURNING id"
        ))
        .bind(list_id)
        .bind(new.parent_id)
        .bind(status_id)
        .bind(&title)
        .bind(new.description.unwrap_or_default())
        .bind(priority)
        .bind(start_date)
        .bind(due_date)
        .bind(new.recurrence.map(|r| json!(r).to_string()))
        .bind(tags_json(&tags))
        .bind(position)
        .bind(a.user_id)
        .bind(a.user_id)
        .bind(&a.via)
        .bind(&a.via)
        .bind(new.sprint_id)
        .bind(points)
        .bind(created_done)
        .fetch_one(&self.pool)
        .await?;

        self.write_assignees(id, &assignees).await?;
        self.write_field_values(id, &fields).await?;
        let task = self.task_raw(id).await?;
        self.log_activity(
            a,
            task.space_id,
            Some(id),
            &task.title,
            "task_created",
            json!({ "list": task.list_name, "status": task.status_name }),
        )
        .await?;
        self.run_automations(a, AutomationEvent::TaskCreated, &task, None).await?;
        self.task_raw(id).await
    }

    pub async fn update_task(&self, a: &Actor, id: i64, patch: TaskPatch) -> Result<Task> {
        Ok(self.update_task_at(a, id, patch, None).await?.0)
    }

    pub(crate) async fn update_task_inner(&self, a: &Actor, id: i64, patch: TaskPatch) -> Result<Task> {
        let cur = self.get_task(a, id).await?;

        let title = match &patch.title {
            Some(t) => required_name(t)?,
            None => cur.title.clone(),
        };
        let description = patch.description.clone().unwrap_or(cur.description.clone());
        let priority = validate_priority(patch.priority.unwrap_or(cur.priority))?;
        let mut start_date = match patch.start_date.clone() {
            Some(d) => validate_date(d)?,
            None => cur.start_date.clone(),
        };
        let mut due_date = match patch.due_date.clone() {
            Some(d) => validate_date(d)?,
            None => cur.due_date.clone(),
        };
        check_date_order(start_date.as_deref(), due_date.as_deref())?;
        let mut recurrence = match patch.recurrence {
            Some(r) => r,
            None => cur.recurrence,
        };
        let tags = patch.tags.clone().map(normalize_tags).unwrap_or(cur.tags.clone());

        // Cambio de lista: el estado se mapea por nombre o pasa al primero.
        let list_id = patch.list_id.unwrap_or(cur.list_id);
        let list_changed = list_id != cur.list_id;
        let target_list = if list_changed {
            self.require_list(a, list_id).await?
        } else {
            self.list_raw(list_id).await?
        };
        let mut parent_id = cur.parent_id;
        let mut status_id = if list_changed {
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

        let assignees = match &patch.assignees {
            Some(ids) => Some(self.resolve_assignees(target_list.space_id, ids).await?),
            None if target_list.space_id != cur.space_id => {
                // Al cambiar de espacio se conservan solo los que también son miembros del nuevo.
                let mut keep = Vec::new();
                for u in &cur.assignees {
                    if self.member_role(u.id, target_list.space_id).await?.is_some() {
                        keep.push(u.id);
                    }
                }
                Some(keep)
            }
            None => None,
        };
        let fields = match &patch.fields {
            Some(map) => self.resolve_field_values(target_list.space_id, target_list.id, map).await?,
            None => Vec::new(),
        };
        let sprint_id = match patch.sprint_id {
            Some(Some(sid)) => {
                self.check_sprint(sid, target_list.space_id).await?;
                Some(sid)
            }
            Some(None) => None,
            // Otro espacio: el sprint no viaja con la tarea.
            None if target_list.space_id != cur.space_id => None,
            None => cur.sprint_id,
        };
        let points = match patch.points {
            Some(p) => validate_points(p)?,
            None => cur.points,
        };

        // Recurrencia: al completarla, vuelve a abrirse con las fechas desplazadas.
        let statuses = self.statuses_raw(list_id).await?;
        let now_done = statuses.iter().find(|s| s.id == status_id).is_some_and(|s| s.is_done);
        let mut recurred: Option<String> = None;
        let mut copy_rule: Option<Recurrence> = None;
        if let (true, false, Some(rule)) = (now_done, cur.is_done, recurrence) {
            if rule.mode == RecurMode::Copy {
                // Se completa de verdad; la repetición pasa a la copia (así reabrirla y volver a
                // completarla no crea otra).
                copy_rule = Some(rule);
                recurrence = None;
            }
        }
        if let (true, false, Some(rule)) = (now_done, cur.is_done, recurrence) {
            let today = crate::today();
            due_date = Some(recurrence::advance(due_date.as_deref(), today, rule));
            start_date = start_date.map(|s| recurrence::advance(Some(&s), today, rule));
            status_id = statuses
                .iter()
                .find(|s| !s.is_done)
                .or(statuses.first())
                .map(|s| s.id)
                .unwrap_or(status_id);
            recurred = due_date.clone();
        }

        let position = match patch.position {
            Some(p) if recurred.is_none() => p,
            _ if status_id != cur.status_id => self.next_position(status_id).await?,
            _ => cur.position,
        };

        let first_status = if list_changed {
            Some(self.resolve_status(list_id, None).await?)
        } else {
            None
        };

        let mut tx = self.pool.begin().await?;
        sqlx::query(&format!(
            "UPDATE tasks SET title = ?, description = ?, status_id = ?, priority = ?, start_date = ?, due_date = ?,
                 recurrence = ?, tags = ?, position = ?, list_id = ?, parent_id = ?, updated_by = ?, updated_via = ?,
                 sprint_id = ?, points = ?,
                 completed_at = CASE WHEN ? THEN COALESCE(completed_at, {NOW}) END,
                 updated_at = {NOW}
             WHERE id = ?"
        ))
        .bind(&title)
        .bind(&description)
        .bind(status_id)
        .bind(priority)
        .bind(&start_date)
        .bind(&due_date)
        .bind(recurrence.map(|r| json!(r).to_string()))
        .bind(tags_json(&tags))
        .bind(position)
        .bind(list_id)
        .bind(parent_id)
        .bind(a.user_id)
        .bind(&a.via)
        .bind(sprint_id)
        .bind(points)
        .bind(now_done && recurred.is_none())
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

        if let Some(ids) = &assignees {
            self.write_assignees(id, ids).await?;
        }
        let changed_fields = self.write_field_values(id, &fields).await?;

        let task = self.task_raw(id).await?;
        if task.due_date != cur.due_date {
            self.rearm_relative_reminders(id, task.due_date.as_deref()).await?;
        }
        let recurred_flag = recurred.is_some();
        self.log_task_changes(a, &cur, &task, &changed_fields, recurred).await?;
        if let Some(rule) = copy_rule {
            let copy = self.recurrence_copy(a, &cur, rule).await?;
            self.log_activity(a, task.space_id, Some(task.id), &task.title, "task_recurred_copy", json!({ "next_due": copy.due_date, "copy_id": copy.id }))
                .await?;
        }

        // Automatizaciones según lo que cambió.
        if recurred_flag || (task.is_done && !cur.is_done) {
            self.run_automations(a, AutomationEvent::TaskCompleted, &task, Some(&cur)).await?;
        }
        if task.status_id != cur.status_id {
            self.run_automations(a, AutomationEvent::StatusChanged, &task, Some(&cur)).await?;
        }
        if task.priority != cur.priority {
            self.run_automations(a, AutomationEvent::PriorityChanged, &task, Some(&cur)).await?;
        }
        if task.assignees.iter().any(|u| !cur.assignees.iter().any(|c| c.id == u.id)) {
            self.run_automations(a, AutomationEvent::AssigneeAdded, &task, Some(&cur)).await?;
        }
        self.task_raw(id).await
    }

    /// La siguiente de una tarea recurrente «con copia»: mismos datos, fechas desplazadas y sus
    /// subtareas abiertas.
    async fn recurrence_copy(&self, a: &Actor, done: &Task, rule: Recurrence) -> Result<Task> {
        let today = crate::today();
        let fields = (!done.fields.is_empty()).then(|| done.fields.clone());
        let copy = Box::pin(self.create_task(
            a,
            NewTask {
                list_id: if done.parent_id.is_some() { None } else { Some(done.list_id) },
                parent_id: done.parent_id,
                title: done.title.clone(),
                description: (!done.description.is_empty()).then(|| done.description.clone()),
                priority: Some(done.priority),
                start_date: done.start_date.as_deref().map(|s| recurrence::advance(Some(s), today, rule)),
                due_date: Some(recurrence::advance(done.due_date.as_deref(), today, rule)),
                recurrence: Some(rule),
                tags: (!done.tags.is_empty()).then(|| done.tags.clone()),
                assignees: (!done.assignees.is_empty()).then(|| done.assignees.iter().map(|u| u.id).collect()),
                fields,
                points: done.points,
                ..Default::default()
            },
        ))
        .await?;
        self.copy_relative_reminders(done.id, copy.id, copy.due_date.as_deref()).await?;
        let subtasks = self
            .list_tasks(a, TaskFilter { parent_id: Some(done.id), include_done: Some(true), ..Default::default() })
            .await?;
        for s in subtasks {
            Box::pin(self.create_task(
                a,
                NewTask {
                    parent_id: Some(copy.id),
                    title: s.title,
                    description: (!s.description.is_empty()).then_some(s.description),
                    priority: Some(s.priority),
                    tags: (!s.tags.is_empty()).then_some(s.tags),
                    assignees: (!s.assignees.is_empty()).then(|| s.assignees.iter().map(|u| u.id).collect()),
                    ..Default::default()
                },
            ))
            .await?;
        }
        self.task_raw(copy.id).await
    }

    /// Registra en la actividad lo que cambió (nada si solo cambió la posición).
    async fn log_task_changes(
        &self,
        a: &Actor,
        before: &Task,
        after: &Task,
        changed_fields: &[String],
        recurred: Option<String>,
    ) -> Result<()> {
        let mut changes: Vec<Value> = Vec::new();
        let mut add = |field: &str, from: Value, to: Value| {
            if from != to {
                changes.push(json!({ "field": field, "from": from, "to": to }));
            }
        };
        add("title", json!(before.title), json!(after.title));
        add("status", json!(before.status_name), json!(after.status_name));
        add("priority", json!(before.priority), json!(after.priority));
        add("start_date", json!(before.start_date), json!(after.start_date));
        add("due_date", json!(before.due_date), json!(after.due_date));
        add("tags", json!(before.tags), json!(after.tags));
        add("recurrence", json!(before.recurrence), json!(after.recurrence));
        add("list", json!(before.list_name), json!(after.list_name));
        add("points", json!(before.points), json!(after.points));
        if before.sprint_id != after.sprint_id {
            let name = |id: Option<i64>| async move {
                match id {
                    Some(id) => sqlx::query_scalar::<_, String>("SELECT name FROM sprints WHERE id = ?")
                        .bind(id)
                        .fetch_optional(&self.pool)
                        .await
                        .ok()
                        .flatten(),
                    None => None,
                }
            };
            let (from, to) = (name(before.sprint_id).await, name(after.sprint_id).await);
            add("sprint", json!(from), json!(to));
        }
        let names = |t: &Task| json!(t.assignees.iter().map(|u| u.name.clone()).collect::<Vec<_>>());
        add("assignees", names(before), names(after));
        if before.description != after.description {
            changes.push(json!({ "field": "description" }));
        }
        for f in changed_fields {
            changes.push(json!({ "field": "custom", "name": f }));
        }

        if let Some(next_due) = recurred {
            return self
                .log_activity(
                    a,
                    after.space_id,
                    Some(after.id),
                    &after.title,
                    "task_recurred",
                    json!({ "next_due": next_due }),
                )
                .await
                .map(|_| ());
        }
        if changes.is_empty() {
            return Ok(());
        }
        let kind = if after.is_done && !before.is_done { "task_completed" } else { "task_updated" };
        self.log_activity(a, after.space_id, Some(after.id), &after.title, kind, json!({ "changes": changes }))
            .await?;
        Ok(())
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
        let task = self.get_task(a, id).await?;
        self.log_activity(a, task.space_id, Some(id), &task.title, "task_deleted", json!({ "list": task.list_name }))
            .await?;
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
            "SELECT id, task_id, author, user_id, via, body, created_at, edited_at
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
        let task = self.get_task(a, task_id).await?;
        let author: String = sqlx::query_scalar("SELECT name FROM users WHERE id = ?")
            .bind(a.user_id)
            .fetch_optional(&self.pool)
            .await?
            .unwrap_or_else(|| "?".into());
        let comment: Comment = sqlx::query_as(
            "INSERT INTO comments (task_id, author, user_id, via, body) VALUES (?, ?, ?, ?, ?)
             RETURNING id, task_id, author, user_id, via, body, created_at, edited_at",
        )
        .bind(task_id)
        .bind(author)
        .bind(a.user_id)
        .bind(&a.via)
        .bind(body)
        .fetch_one(&self.pool)
        .await?;
        let excerpt: String = body.chars().take(200).collect();
        self.log_activity(a, task.space_id, Some(task_id), &task.title, "comment_added", json!({ "body": excerpt }))
            .await?;
        self.run_automations(a, AutomationEvent::CommentAdded, &task, None).await?;
        Ok(comment)
    }

    /// Comentario propio de la tarea, comprobando antes que el usuario tenga acceso a ella.
    async fn own_comment(&self, a: &Actor, task_id: i64, comment_id: i64) -> Result<Comment> {
        self.get_task(a, task_id).await?;
        let comment: Option<Comment> = sqlx::query_as(
            "SELECT id, task_id, author, user_id, via, body, created_at, edited_at
             FROM comments WHERE id = ? AND task_id = ?",
        )
        .bind(comment_id)
        .bind(task_id)
        .fetch_optional(&self.pool)
        .await?;
        let comment = comment.ok_or_else(|| Error::NotFound(format!("comentario {comment_id}")))?;
        if comment.user_id != Some(a.user_id) {
            return Err(Error::Forbidden("solo puedes editar o borrar tus propios comentarios".into()));
        }
        Ok(comment)
    }

    /// Edita el texto de un comentario propio y marca la fecha de edición.
    pub async fn edit_comment(&self, a: &Actor, task_id: i64, comment_id: i64, new: NewComment) -> Result<Comment> {
        let body = new.body.trim();
        if body.is_empty() {
            return Err(Error::Invalid("el comentario está vacío".into()));
        }
        self.own_comment(a, task_id, comment_id).await?;
        let comment: Comment = sqlx::query_as(&format!(
            "UPDATE comments SET body = ?, edited_at = {NOW} WHERE id = ? AND task_id = ?
             RETURNING id, task_id, author, user_id, via, body, created_at, edited_at"
        ))
        .bind(body)
        .bind(comment_id)
        .bind(task_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(comment)
    }

    /// Borra un comentario propio.
    pub async fn delete_comment(&self, a: &Actor, task_id: i64, comment_id: i64) -> Result<()> {
        self.own_comment(a, task_id, comment_id).await?;
        sqlx::query("DELETE FROM comments WHERE id = ? AND task_id = ?")
            .bind(comment_id)
            .bind(task_id)
            .execute(&self.pool)
            .await?;
        Ok(())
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

fn validate_points(p: Option<f64>) -> Result<Option<f64>> {
    match p {
        Some(v) if !v.is_finite() || v < 0.0 || v > 10_000.0 => {
            Err(Error::Invalid("los puntos deben estar entre 0 y 10000".into()))
        }
        other => Ok(other),
    }
}

fn check_date_order(start: Option<&str>, due: Option<&str>) -> Result<()> {
    if let (Some(s), Some(d)) = (start, due) {
        if s > d {
            return Err(Error::Invalid("la fecha de inicio no puede ser posterior a la de vencimiento".into()));
        }
    }
    Ok(())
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
            .create_list(&a, NewList { space_id: space.id, name: "Sprint".into(), folder_id: None })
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
        let dir = std::env::temp_dir().join(format!("elyptia-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("elyptia.db")).await.unwrap();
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

    #[tokio::test]
    async fn carpetas() {
        let (db, a) = setup().await;
        let folder = db.create_folder(&a, NewFolder { space_id: 1, name: "Clientes".into() }).await.unwrap();
        let list = db
            .create_list(&a, NewList { space_id: 1, name: "Acme".into(), folder_id: Some(folder.id) })
            .await
            .unwrap();
        assert_eq!(list.list.folder_id, Some(folder.id));
        let tree = db.tree(&a).await.unwrap();
        assert_eq!(tree[0].folders.len(), 1);
        assert_eq!(tree[0].lists.iter().filter(|l| l.list.folder_id == Some(folder.id)).count(), 1);

        // Sacarla de la carpeta
        let moved = db
            .update_list(&a, list.list.id, ListPatch { folder_id: Some(None), ..Default::default() })
            .await
            .unwrap();
        assert_eq!(moved.folder_id, None);

        // Una carpeta de otro espacio no vale
        let other = db.create_space(&a, NewSpace { name: "Otro".into(), color: None }).await.unwrap();
        assert!(matches!(
            db.create_list(&a, NewList { space_id: other.id, name: "x".into(), folder_id: Some(folder.id) }).await,
            Err(Error::Invalid(_))
        ));

        // Borrar la carpeta borra sus listas
        db.update_list(&a, list.list.id, ListPatch { folder_id: Some(Some(folder.id)), ..Default::default() })
            .await
            .unwrap();
        db.delete_folder(&a, folder.id).await.unwrap();
        assert!(matches!(db.get_list(&a, list.list.id).await, Err(Error::NotFound(_))));
    }

    #[tokio::test]
    async fn responsables_fechas_y_actividad() {
        let (db, a) = setup().await;
        let t = db
            .create_task(
                &a,
                NewTask {
                    list_id: Some(1),
                    title: "Planificar".into(),
                    start_date: Some("2026-12-01".into()),
                    due_date: Some("2026-12-10".into()),
                    assignees: Some(vec![a.user_id, a.user_id]),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(t.assignees.len(), 1);
        assert_eq!(t.start_date.as_deref(), Some("2026-12-01"));

        // Inicio posterior al vencimiento
        assert!(matches!(
            db.update_task(&a, t.id, TaskPatch { start_date: Some(Some("2026-12-20".into())), ..Default::default() }).await,
            Err(Error::Invalid(_))
        ));
        // Alguien que no es miembro
        assert!(matches!(
            db.update_task(&a, t.id, TaskPatch { assignees: Some(vec![999]), ..Default::default() }).await,
            Err(Error::Invalid(_))
        ));

        let updated = db
            .update_task(&a, t.id, TaskPatch { priority: Some(1), assignees: Some(vec![]), ..Default::default() })
            .await
            .unwrap();
        assert!(updated.assignees.is_empty());

        // Solo cambiar la posición no ensucia la actividad
        db.update_task(&a, t.id, TaskPatch { position: Some(5.0), ..Default::default() }).await.unwrap();
        let activity = db.task_activity(&a, t.id).await.unwrap();
        let kinds: Vec<&str> = activity.iter().map(|x| x.kind.as_str()).collect();
        assert_eq!(kinds, vec!["task_created", "task_updated"]);
        let changes = activity[1].data["changes"].as_array().unwrap();
        assert!(changes.iter().any(|c| c["field"] == "priority" && c["to"] == 1));
        assert!(changes.iter().any(|c| c["field"] == "assignees"));
    }

    #[tokio::test]
    async fn campos_de_lista_y_de_carpeta() {
        let (db, a) = setup().await;
        let folder = db.create_folder(&a, NewFolder { space_id: 1, name: "Clientes".into() }).await.unwrap();
        let acme = db.create_list(&a, NewList { space_id: 1, name: "Acme".into(), folder_id: Some(folder.id) }).await.unwrap().list.id;
        let globex = db.create_list(&a, NewList { space_id: 1, name: "Globex".into(), folder_id: Some(folder.id) }).await.unwrap().list.id;
        let de_lista = db.create_field(&a, 1, NewField { name: "Contrato".into(), list_id: Some(acme), ..Default::default() }).await.unwrap();
        let de_carpeta = db.create_field(&a, 1, NewField { name: "Horas".into(), kind: FieldKind::Number, folder_id: Some(folder.id), ..Default::default() }).await.unwrap();
        assert_eq!((de_lista.list_id, de_carpeta.folder_id), (Some(acme), Some(folder.id)));
        assert!(db.create_field(&a, 1, NewField { name: "X".into(), list_id: Some(acme), folder_id: Some(folder.id), ..Default::default() }).await.is_err());

        let fields = |pairs: &[(&str, Value)]| Some(pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect());
        // En su lista sí; en otra de la carpeta solo el de carpeta; fuera de la carpeta, ninguno
        let t = db.create_task(&a, NewTask { list_id: Some(acme), title: "A".into(), fields: fields(&[("Contrato", json!("C-1")), ("Horas", json!(3))]), ..Default::default() }).await.unwrap();
        assert_eq!(t.fields.len(), 2);
        let err = db.create_task(&a, NewTask { list_id: Some(globex), title: "B".into(), fields: fields(&[("Contrato", json!("C-2"))]), ..Default::default() }).await.unwrap_err();
        assert!(err.to_string().contains("no se usa en esta lista"), "{err}");
        assert!(db.create_task(&a, NewTask { list_id: Some(globex), title: "B".into(), fields: fields(&[("Horas", json!(1))]), ..Default::default() }).await.is_ok());
        assert!(db.create_task(&a, NewTask { list_id: Some(1), title: "C".into(), fields: fields(&[("Horas", json!(1))]), ..Default::default() }).await.is_err());

        // Pasar el campo a todo el espacio
        let todo = db.update_field(&a, de_carpeta.id, FieldPatch { folder_id: Some(None), ..Default::default() }).await.unwrap();
        assert_eq!((todo.list_id, todo.folder_id), (None, None));
        assert!(db.create_task(&a, NewTask { list_id: Some(1), title: "D".into(), fields: fields(&[("Horas", json!(1))]), ..Default::default() }).await.is_ok());

        // Exportar e importar conserva el ámbito
        let export = db.export_json(&a, Some(1)).await.unwrap();
        let report = db.import_json(&a, &export, false).await.unwrap();
        let copy = db.tree(&a).await.unwrap().into_iter().find(|s| s.space.id == report.spaces[0].id).unwrap();
        let contrato = copy.fields.iter().find(|f| f.name == "Contrato").unwrap();
        let acme2 = copy.lists.iter().find(|l| l.list.name == "Acme").unwrap().list.id;
        assert_eq!(contrato.list_id, Some(acme2));

        // Mover la lista a otro espacio: su campo va con ella
        let otro = db.create_space(&a, NewSpace { name: "Otro".into(), color: None }).await.unwrap();
        db.update_list(&a, acme, ListPatch { space_id: Some(otro.id), ..Default::default() }).await.unwrap();
        let moved = db.tree(&a).await.unwrap().into_iter().find(|s| s.space.id == otro.id).unwrap();
        assert!(moved.fields.iter().any(|f| f.name == "Contrato" && f.list_id == Some(acme)));
    }

    #[tokio::test]
    async fn recurrencia_al_completar() {
        let (db, a) = setup().await;
        let t = db
            .create_task(
                &a,
                NewTask {
                    list_id: Some(1),
                    title: "Pagar el alquiler".into(),
                    start_date: Some("2027-01-25".into()),
                    due_date: Some("2027-01-31".into()),
                    recurrence: Some(Recurrence { freq: Freq::Monthly, interval: 1, mode: RecurMode::Reopen }),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        let after = db.complete_task(&a, t.id).await.unwrap();
        assert!(!after.is_done, "se reabre");
        assert_eq!(after.due_date.as_deref(), Some("2027-02-28"));
        assert_eq!(after.start_date.as_deref(), Some("2027-02-25"));
        let kinds: Vec<String> = db.task_activity(&a, t.id).await.unwrap().into_iter().map(|x| x.kind).collect();
        assert!(kinds.contains(&"task_recurred".to_string()));

        // Con copia: se completa, y la siguiente es otra tarea (con sus subtareas abiertas)
        let rutina = db
            .create_task(&a, NewTask {
                list_id: Some(1),
                title: "Revisión semanal".into(),
                due_date: Some("2027-01-04".into()),
                tags: Some(vec!["rutina".into()]),
                recurrence: Some(Recurrence { freq: Freq::Weekly, interval: 1, mode: RecurMode::Copy }),
                ..Default::default()
            })
            .await
            .unwrap();
        db.create_task(&a, NewTask { parent_id: Some(rutina.id), title: "Bandeja a cero".into(), ..Default::default() }).await.unwrap();
        let sub = db.list_tasks(&a, TaskFilter { parent_id: Some(rutina.id), ..Default::default() }).await.unwrap()[0].id;
        db.complete_task(&a, sub).await.unwrap();
        let done = db.complete_task(&a, rutina.id).await.unwrap();
        assert!(done.is_done, "la de esta semana queda terminada");
        assert_eq!((done.due_date.as_deref(), done.recurrence), (Some("2027-01-04"), None));
        let all = db.list_tasks(&a, TaskFilter { list_id: Some(1), q: Some("Revisión semanal".into()), ..Default::default() }).await.unwrap();
        let next = all.iter().find(|x| x.id != rutina.id).expect("la copia");
        assert_eq!(next.due_date.as_deref(), Some("2027-01-11"));
        assert!(!next.is_done);
        assert_eq!(next.tags, ["rutina"]);
        assert_eq!(next.recurrence.map(|r| r.mode), Some(RecurMode::Copy));
        let subs = db.list_tasks(&a, TaskFilter { parent_id: Some(next.id), ..Default::default() }).await.unwrap();
        assert_eq!((subs.len(), subs[0].is_done), (1, false), "subtareas abiertas");
        let kinds: Vec<String> = db.task_activity(&a, rutina.id).await.unwrap().into_iter().map(|x| x.kind).collect();
        assert!(kinds.contains(&"task_recurred_copy".to_string()), "{kinds:?}");
        // Reabrir y volver a completar la vieja no crea otra copia
        let open = db.statuses(&a, 1).await.unwrap().into_iter().find(|s| !s.is_done).unwrap().id;
        db.update_task(&a, rutina.id, TaskPatch { status_id: Some(open), ..Default::default() }).await.unwrap();
        db.complete_task(&a, rutina.id).await.unwrap();
        assert_eq!(db.list_tasks(&a, TaskFilter { list_id: Some(1), q: Some("Revisión semanal".into()), include_done: Some(true), ..Default::default() }).await.unwrap().len(), 2);

        // Sin recurrencia se completa normalmente
        let plain = db
            .update_task(&a, t.id, TaskPatch { recurrence: Some(None), ..Default::default() })
            .await
            .unwrap();
        assert_eq!(plain.recurrence, None);
        assert!(db.complete_task(&a, t.id).await.unwrap().is_done);
    }

    #[tokio::test]
    async fn dependencias() {
        let (db, a) = setup().await;
        let new = |title: &str| NewTask { list_id: Some(1), title: title.into(), ..Default::default() };
        let diseno = db.create_task(&a, new("Diseño")).await.unwrap();
        let codigo = db.create_task(&a, new("Código")).await.unwrap();
        let pruebas = db.create_task(&a, new("Pruebas")).await.unwrap();

        db.add_dependency(&a, codigo.id, diseno.id).await.unwrap();
        db.add_dependency(&a, pruebas.id, codigo.id).await.unwrap();
        assert!(db.get_task(&a, codigo.id).await.unwrap().blocked);

        // Ciclo directo e indirecto
        assert!(matches!(db.add_dependency(&a, diseno.id, codigo.id).await, Err(Error::Invalid(_))));
        assert!(matches!(db.add_dependency(&a, diseno.id, pruebas.id).await, Err(Error::Invalid(_))));
        assert!(matches!(db.add_dependency(&a, diseno.id, diseno.id).await, Err(Error::Invalid(_))));

        let detail = db.task_detail(&a, codigo.id).await.unwrap();
        assert_eq!(detail.blocked_by[0].id, diseno.id);
        assert_eq!(detail.blocking[0].id, pruebas.id);

        // Al terminar la que bloquea, deja de estar bloqueada
        db.complete_task(&a, diseno.id).await.unwrap();
        assert!(!db.get_task(&a, codigo.id).await.unwrap().blocked);

        db.remove_dependency(&a, pruebas.id, codigo.id).await.unwrap();
        assert!(matches!(db.remove_dependency(&a, pruebas.id, codigo.id).await, Err(Error::NotFound(_))));
    }

    #[tokio::test]
    async fn campos_personalizados() {
        let (db, a) = setup().await;
        let cliente = db
            .create_field(
                &a,
                1,
                NewField {
                    name: "Cliente".into(),
                    kind: FieldKind::Select,
                    options: vec![
                        FieldOption { id: String::new(), name: "Acme".into(), color: None },
                        FieldOption { id: String::new(), name: "Globex".into(), color: None },
                    ],
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert!(cliente.options.iter().all(|o| o.id.starts_with("opt_")));
        let horas = db
            .create_field(&a, 1, NewField { name: "Horas".into(), kind: FieldKind::Number, options: vec![], ..Default::default() })
            .await
            .unwrap();
        db.create_field(&a, 1, NewField { name: "Web".into(), kind: FieldKind::Url, options: vec![], ..Default::default() })
            .await
            .unwrap();
        assert!(matches!(
            db.create_field(&a, 1, NewField { name: "horas".into(), kind: FieldKind::Text, options: vec![], ..Default::default() }).await,
            Err(Error::Invalid(_))
        ));

        // Por nombre de campo y nombre de opción
        let mut values = std::collections::BTreeMap::new();
        values.insert("Cliente".to_string(), json!("acme"));
        values.insert(horas.id.to_string(), json!("2,5"));
        let t = db
            .create_task(&a, NewTask { list_id: Some(1), title: "Propuesta".into(), fields: Some(values), ..Default::default() })
            .await
            .unwrap();
        assert_eq!(t.fields[&cliente.id.to_string()], json!(cliente.options[0].id));
        assert_eq!(t.fields[&horas.id.to_string()], json!(2.5));

        // Valores inválidos no crean la tarea a medias
        let before = db.list_tasks(&a, TaskFilter::default()).await.unwrap().len();
        let mut bad = std::collections::BTreeMap::new();
        bad.insert("Web".to_string(), json!("no-es-url"));
        assert!(matches!(
            db.create_task(&a, NewTask { list_id: Some(1), title: "x".into(), fields: Some(bad), ..Default::default() }).await,
            Err(Error::Invalid(_))
        ));
        assert_eq!(db.list_tasks(&a, TaskFilter::default()).await.unwrap().len(), before);

        // null borra; quitar una opción borra sus valores
        let mut clear = std::collections::BTreeMap::new();
        clear.insert("Horas".to_string(), Value::Null);
        let t = db.update_task(&a, t.id, TaskPatch { fields: Some(clear), ..Default::default() }).await.unwrap();
        assert!(!t.fields.contains_key(&horas.id.to_string()));
        db.update_field(&a, cliente.id, FieldPatch { options: Some(vec![cliente.options[1].clone()]), ..Default::default() })
            .await
            .unwrap();
        assert!(db.get_task(&a, t.id).await.unwrap().fields.is_empty());
    }

    #[tokio::test]
    async fn control_de_tiempo() {
        let (db, a) = setup().await;
        let t = db.create_task(&a, NewTask { list_id: Some(1), title: "Programar".into(), ..Default::default() }).await.unwrap();
        let t2 = db.create_task(&a, NewTask { list_id: Some(1), title: "Revisar".into(), ..Default::default() }).await.unwrap();

        let running = db.start_timer(&a, t.id).await.unwrap();
        assert!(running.ended_at.is_none());
        assert_eq!(db.running_timer(&a).await.unwrap().unwrap().task_id, t.id);

        // Iniciar otro detiene el primero
        db.start_timer(&a, t2.id).await.unwrap();
        assert_eq!(db.running_timer(&a).await.unwrap().unwrap().task_id, t2.id);
        let stopped = db.stop_timer(&a).await.unwrap().unwrap();
        assert!(stopped.ended_at.is_some());
        assert!(db.running_timer(&a).await.unwrap().is_none());

        let entry = db
            .add_time_entry(&a, t.id, NewTimeEntry { started_at: None, minutes: 90, note: "Refactor".into() })
            .await
            .unwrap();
        assert_eq!(entry.duration, 5400);
        assert!(db.get_task(&a, t.id).await.unwrap().time_spent >= 5400);
        assert!(matches!(
            db.add_time_entry(&a, t.id, NewTimeEntry { started_at: None, minutes: 0, note: String::new() }).await,
            Err(Error::Invalid(_))
        ));
        db.delete_time_entry(&a, entry.id).await.unwrap();
        assert_eq!(db.task_detail(&a, t.id).await.unwrap().time_entries.len(), 1);
    }

    #[tokio::test]
    async fn bandeja_de_entrada() {
        let (db, a) = setup().await;
        let agent = Actor::via(a.user_id, "Claude Code");

        // Lo que hago yo desde la interfaz no me notifica
        let t = db.create_task(&a, NewTask { list_id: Some(1), title: "Mía".into(), ..Default::default() }).await.unwrap();
        assert_eq!(db.unread_count(&a).await.unwrap(), 0);

        // Lo que hace un agente en mi nombre, sí
        db.complete_task(&agent, t.id).await.unwrap();
        db.add_comment(&agent, t.id, NewComment { body: "Terminado".into() }).await.unwrap();
        assert_eq!(db.unread_count(&a).await.unwrap(), 2);
        let inbox = db.inbox(&a, true, 50).await.unwrap();
        assert_eq!(inbox[0].activity.kind, "comment_added");
        assert_eq!(inbox[1].activity.kind, "task_completed");
        assert_eq!(inbox[1].activity.via.as_deref(), Some("Claude Code"));

        db.mark_read(&a, Some(&[inbox[0].id])).await.unwrap();
        assert_eq!(db.unread_count(&a).await.unwrap(), 1);
        db.mark_read(&a, None).await.unwrap();
        assert_eq!(db.unread_count(&a).await.unwrap(), 0);
        assert_eq!(db.inbox(&a, false, 50).await.unwrap().len(), 2);

        // Al borrar la tarea, la actividad conserva el título
        db.delete_task(&agent, t.id).await.unwrap();
        let last = &db.inbox(&a, false, 50).await.unwrap()[0];
        assert_eq!((last.activity.kind.as_str(), last.activity.task_title.as_str(), last.activity.task_id), ("task_deleted", "Mía", None));
    }

    #[tokio::test]
    async fn vistas_guardadas() {
        let (db, a) = setup().await;
        let v = db
            .create_view(&a, 1, NewView { name: "Urgentes".into(), kind: "table".into(), config: json!({ "filters": [{ "field": "priority", "op": "is", "value": 1 }] }) })
            .await
            .unwrap();
        assert_eq!(v.config["filters"][0]["value"], 1);
        assert!(matches!(
            db.create_view(&a, 1, NewView { name: "x".into(), kind: "mapa".into(), config: Value::Null }).await,
            Err(Error::Invalid(_))
        ));
        let v = db.update_view(&a, v.id, ViewPatch { kind: Some("calendar".into()), ..Default::default() }).await.unwrap();
        assert_eq!(v.kind, "calendar");
        assert_eq!(db.list_views(&a, 1).await.unwrap().len(), 1);
        db.delete_view(&a, v.id).await.unwrap();
        assert!(db.list_views(&a, 1).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn filtros_nuevos() {
        let (db, a) = setup().await;
        let new = |title: &str, due: Option<&str>, assign: bool| NewTask {
            list_id: Some(1),
            title: title.into(),
            due_date: due.map(Into::into),
            assignees: assign.then(|| vec![a.user_id]),
            ..Default::default()
        };
        db.create_task(&a, new("a", Some("2026-12-01"), true)).await.unwrap();
        db.create_task(&a, new("b", Some("2026-12-15"), false)).await.unwrap();
        db.create_task(&a, new("c", None, true)).await.unwrap();
        let f = |due_from: Option<&str>, due_to: Option<&str>, assignee: Option<i64>| TaskFilter {
            due_from: due_from.map(Into::into),
            due_to: due_to.map(Into::into),
            assignee_id: assignee,
            ..Default::default()
        };
        assert_eq!(db.list_tasks(&a, f(Some("2026-12-10"), None, None)).await.unwrap().len(), 1);
        assert_eq!(db.list_tasks(&a, f(Some("2026-12-01"), Some("2026-12-31"), None)).await.unwrap().len(), 2);
        assert_eq!(db.list_tasks(&a, f(None, None, Some(a.user_id))).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn workspace_inicial_y_pertenencia() {
        let db = Db::open_in_memory().await.unwrap();
        let ws = sqlx::query_as::<_, Workspace>("SELECT * FROM workspaces")
            .fetch_all(&db.pool)
            .await
            .unwrap();
        assert_eq!(ws.len(), 1);
        assert_eq!((ws[0].id, ws[0].name.as_str(), ws[0].color.as_str()), (1, "Mi espacio de trabajo", "#14b8a6"));
        assert!(db.workspaces(1).await.unwrap().is_empty());

        let ana = db
            .create_user(NewUser { username: "ana".into(), name: "Ana".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        let luis = db
            .create_user(NewUser { username: "luis".into(), name: "Luis".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        let a = Actor::user(ana.id);

        assert_eq!(db.workspace_role(ana.id, 1).await.unwrap(), Some(WorkspaceRole::Owner));
        assert!(db.workspace_role(luis.id, 1).await.unwrap().is_none());
        let luis_ws = db.workspaces(luis.id).await.unwrap();
        assert_eq!(luis_ws.len(), 1);
        assert_ne!(luis_ws[0].id, 1);
        assert_eq!(db.workspace_role(luis.id, luis_ws[0].id).await.unwrap(), Some(WorkspaceRole::Owner));
        assert!(db.workspace_role(ana.id, 99).await.unwrap().is_none());
        assert_eq!(db.workspaces(ana.id).await.unwrap().len(), 1);
        assert_eq!(db.workspaces(99).await.unwrap().len(), 0);

        let space = db.tree(&a).await.unwrap().remove(0).space;
        assert_eq!(space.workspace_id, 1, "los espacios existentes viven en el workspace inicial");
        let creado = db.create_space(&a, NewSpace { name: "Trabajo".into(), color: None }).await.unwrap();
        assert_eq!(creado.workspace_id, 1);
        assert_eq!(db.workspace_role(ana.id, 1).await.unwrap(), Some(WorkspaceRole::Owner), "crear espacios no quita ni duplica el rol");
        assert_eq!(db.workspaces(ana.id).await.unwrap()[0].id, 1);
    }

    #[tokio::test]
    async fn migracion_0015_conserva_datos_de_una_base_antigua() {
        // Base en memoria con el esquema publicado hasta 0014 y datos de ejemplo.
        let opts = SqliteConnectOptions::new().in_memory(true).foreign_keys(true);
        let pool = SqlitePoolOptions::new().max_connections(1).connect_with(opts).await.unwrap();
        for sql in [
            include_str!("../migrations/0001_init.sql"),
            include_str!("../migrations/0002_users.sql"),
            include_str!("../migrations/0003_clickup_core.sql"),
            include_str!("../migrations/0004_advanced.sql"),
            include_str!("../migrations/0005_token_scopes.sql"),
            include_str!("../migrations/0006_push.sql"),
            include_str!("../migrations/0007_sync.sql"),
            include_str!("../migrations/0008_collab.sql"),
            include_str!("../migrations/0009_people.sql"),
            include_str!("../migrations/0010_offline.sql"),
            include_str!("../migrations/0011_field_scope.sql"),
            include_str!("../migrations/0012_time_rules.sql"),
            include_str!("../migrations/0013_doc_tree.sql"),
            include_str!("../migrations/0014_team.sql"),
        ] {
            sqlx::raw_sql(sql).execute(&pool).await.unwrap();
        }
        sqlx::query("INSERT INTO users (id, username, name, password_hash, is_admin) VALUES (1, 'ana', 'Ana', 'x', 1), (2, 'luis', 'Luis', 'x', 0)")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO spaces (id, name, agent_instructions) VALUES (2, 'Proyecto', 'Revisa las pruebas')")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO space_members (space_id, user_id, role) VALUES (1, 1, 'owner'), (2, 1, 'owner'), (2, 2, 'editor')")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO lists (id, space_id, name) VALUES (2, 2, 'Sprint')")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO statuses (id, list_id, name, is_done) VALUES (4, 2, 'Hecho', 1)")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO tasks (id, list_id, status_id, title) VALUES (7, 2, 4, 'Migrar')")
            .execute(&pool).await.unwrap();

        sqlx::raw_sql(include_str!("../migrations/0015_workspaces.sql")).execute(&pool).await.unwrap();

        let ws: Workspace = sqlx::query_as("SELECT * FROM workspaces WHERE id = 1").fetch_one(&pool).await.unwrap();
        assert_eq!((ws.name.as_str(), ws.color.as_str()), ("Mi espacio de trabajo", "#14b8a6"));
        let spaces: Vec<(i64, i64, String)> = sqlx::query_as("SELECT id, workspace_id, agent_instructions FROM spaces ORDER BY id")
            .fetch_all(&pool).await.unwrap();
        assert_eq!(spaces, vec![(1, 1, String::new()), (2, 1, "Revisa las pruebas".into())]);
        let members: Vec<(i64, i64, String)> = sqlx::query_as("SELECT workspace_id, user_id, role FROM workspace_members ORDER BY user_id")
            .fetch_all(&pool).await.unwrap();
        assert_eq!(members, vec![(1, 1, "owner".into()), (1, 2, "member".into())]);
        let task: String = sqlx::query_scalar("SELECT title FROM tasks WHERE id = 7").fetch_one(&pool).await.unwrap();
        assert_eq!(task, "Migrar");
        let space_members: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM space_members").fetch_one(&pool).await.unwrap();
        assert_eq!(space_members, 3, "la visibilidad por espacio no cambia");
        let fk: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pragma_foreign_key_check").fetch_one(&pool).await.unwrap();
        assert_eq!(fk, 0);
    }

    #[tokio::test]
    async fn migracion_0016_conserva_invitaciones_y_acceso() {
        let opts = SqliteConnectOptions::new().in_memory(true).foreign_keys(true);
        let pool = SqlitePoolOptions::new().max_connections(1).connect_with(opts).await.unwrap();
        for sql in [
            include_str!("../migrations/0001_init.sql"),
            include_str!("../migrations/0002_users.sql"),
            include_str!("../migrations/0003_clickup_core.sql"),
            include_str!("../migrations/0004_advanced.sql"),
            include_str!("../migrations/0005_token_scopes.sql"),
            include_str!("../migrations/0006_push.sql"),
            include_str!("../migrations/0007_sync.sql"),
            include_str!("../migrations/0008_collab.sql"),
            include_str!("../migrations/0009_people.sql"),
            include_str!("../migrations/0010_offline.sql"),
            include_str!("../migrations/0011_field_scope.sql"),
            include_str!("../migrations/0012_time_rules.sql"),
            include_str!("../migrations/0013_doc_tree.sql"),
            include_str!("../migrations/0014_team.sql"),
            include_str!("../migrations/0015_workspaces.sql"),
        ] {
            sqlx::raw_sql(sql).execute(&pool).await.unwrap();
        }
        sqlx::query("INSERT INTO users (id, username, name, password_hash, is_admin) VALUES (1, 'ana', 'Ana', 'x', 1), (2, 'luis', 'Luis', 'x', 0)")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO spaces (id, name, workspace_id) VALUES (2, 'Proyecto', 1)")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO space_members (space_id, user_id, role) VALUES (1, 1, 'owner'), (2, 1, 'owner'), (2, 2, 'editor')")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO workspace_members (workspace_id, user_id, role) VALUES (1, 1, 'owner'), (1, 2, 'member')")
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO invites (token_hash, space_id, role, expires_at, person_id) VALUES ('hash', 2, 'editor', '2099-01-01T00:00:00.000Z', 2)")
            .execute(&pool).await.unwrap();

        sqlx::raw_sql(include_str!("../migrations/0016_workspace_team.sql")).execute(&pool).await.unwrap();

        let inv: (i64, String, bool) = sqlx::query_as("SELECT workspace_id, role, all_spaces FROM workspace_invites WHERE token_hash = 'hash'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(inv, (1, "member".into(), false));
        let grant: (i64, String) = sqlx::query_as("SELECT space_id, role FROM workspace_invite_spaces")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(grant, (2, "editor".into()));
        let old_invites: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'invites'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(old_invites, 0);
        // La vista efectiva: el propietario del workspace ve todos los espacios; luis solo el suyo.
        let ana_spaces: Vec<i64> = sqlx::query_scalar("SELECT space_id FROM effective_space_members WHERE user_id = 1 ORDER BY space_id")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(ana_spaces, vec![1, 2]);
        let luis_spaces: Vec<i64> = sqlx::query_scalar("SELECT space_id FROM effective_space_members WHERE user_id = 2")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(luis_spaces, vec![2], "solo el espacio donde era explícitamente miembro");
        let fk: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pragma_foreign_key_check").fetch_one(&pool).await.unwrap();
        assert_eq!(fk, 0);
    }

    #[tokio::test]
    async fn aislamiento_entre_workspaces() {
        let (db, a1) = setup().await;
        let ws2 = db.create_workspace(&a1, NewWorkspace { name: "Segundo".into(), color: Some("#3b82f6".into()) }).await.unwrap();
        assert_eq!((ws2.name.as_str(), ws2.role.as_str()), ("Segundo", "owner"));
        let a2 = Actor::user(a1.user_id).in_workspace(Some(ws2.id));
        let (a1, a1_none) = (a1.clone().in_workspace(Some(1)), a1);

        let list1 = db.tree(&a1_none).await.unwrap()[0].lists[0].list.id;
        let t1 = db.create_task(&a1_none, NewTask { list_id: Some(list1), title: "Del primero".into(), ..Default::default() }).await.unwrap();
        let tree2 = db.tree(&a2).await.unwrap();
        assert_eq!(tree2.len(), 1);
        assert_eq!(tree2[0].space.name, "Personal");
        assert_ne!(tree2[0].space.id, 1);
        let list2 = tree2[0].lists[0].list.id;
        let t2 = db.create_task(&a2, NewTask { list_id: Some(list2), title: "Del segundo".into(), ..Default::default() }).await.unwrap();

        // Tareas, espacios y listas no se cruzan
        assert_eq!(db.list_tasks(&a1, TaskFilter::default()).await.unwrap().iter().map(|t| t.id).collect::<Vec<_>>(), vec![t1.id]);
        assert_eq!(db.list_tasks(&a2, TaskFilter::default()).await.unwrap().iter().map(|t| t.id).collect::<Vec<_>>(), vec![t2.id]);
        assert!(matches!(db.get_task(&a1, t2.id).await, Err(Error::NotFound(_))));
        assert!(matches!(db.get_task(&a2, t1.id).await, Err(Error::NotFound(_))));
        assert!(matches!(db.get_space(&a1, tree2[0].space.id).await, Err(Error::NotFound(_))));
        assert!(matches!(db.get_list(&a1, list2).await, Err(Error::NotFound(_))));
        assert!(matches!(db.create_list(&a1, NewList { space_id: tree2[0].space.id, name: "X".into(), folder_id: None }).await, Err(Error::NotFound(_))));

        // Docs
        let d1 = db.create_doc(&a1, NewDoc { space_id: 1, title: "Doc 1".into(), ..Default::default() }).await.unwrap();
        let d2 = db.create_doc(&a2, NewDoc { space_id: tree2[0].space.id, title: "Doc 2".into(), ..Default::default() }).await.unwrap();
        assert_eq!(db.list_docs(&a1, None, None).await.unwrap().iter().map(|d| d.id).collect::<Vec<_>>(), vec![d1.summary.id]);
        assert_eq!(db.list_docs(&a2, None, None).await.unwrap().iter().map(|d| d.id).collect::<Vec<_>>(), vec![d2.summary.id]);
        assert!(matches!(db.get_doc(&a1, d2.summary.id).await, Err(Error::NotFound(_))));

        // Temporizador: empezar en el segundo no se ve ni se para desde el primero
        let timer = db.start_timer(&a2, t2.id).await.unwrap();
        assert!(db.running_timer(&a1).await.unwrap().is_none());
        assert_eq!(db.running_timer(&a2).await.unwrap().unwrap().id, timer.id);
        assert!(db.stop_timer(&a1).await.unwrap().is_none());
        assert_eq!(db.stop_timer(&a2).await.unwrap().unwrap().id, timer.id);

        // Bandeja: una notificación del segundo workspace no sale en el primero
        db.mark_read(&a2, None).await.unwrap();
        let agent2 = Actor::via(a1.user_id, "agente").in_workspace(Some(ws2.id));
        db.complete_task(&agent2, t2.id).await.unwrap();
        assert_eq!(db.unread_count(&a1).await.unwrap(), 0);
        assert_eq!(db.unread_count(&a2).await.unwrap(), 1);
        assert!(db.inbox(&a1, false, 50).await.unwrap().is_empty());

        // Renombrar solo owner/admin
        let renombrado = db.update_workspace(&a1_none, ws2.id, WorkspacePatch { name: Some("Renombrado".into()), color: None }).await.unwrap();
        assert_eq!(renombrado.name, "Renombrado");
        assert_eq!(db.workspace_list(a1.user_id).await.unwrap().len(), 2);
        assert_eq!(db.workspace_list(a1.user_id).await.unwrap()[1].name, "Renombrado");

        // Eliminar un workspace: solo su propietario, y nunca el último que le queda
        let luis = db
            .create_user(NewUser { username: "luis".into(), name: "Luis".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        let a2 = Actor::user(a1.user_id).in_workspace(Some(ws2.id));
        db.add_workspace_member(
            &a2,
            ws2.id,
            crate::team::AddWorkspaceMember { username: "luis".into(), role: Some("admin".into()), all_spaces: true, space_ids: None },
        )
        .await
        .unwrap();
        assert!(matches!(db.delete_workspace(&Actor::user(luis.id), ws2.id).await, Err(Error::Forbidden(_))));
        let list2 = db.tree(&a2).await.unwrap()[0].lists[0].list.id;
        db.create_task(&a2, NewTask { list_id: Some(list2), title: "Se va".into(), ..Default::default() }).await.unwrap();
        db.delete_workspace(&a2, ws2.id).await.unwrap();
        assert!(db.workspaces(a1.user_id).await.unwrap().iter().all(|w| w.id != ws2.id));
        let spaces_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM spaces WHERE workspace_id = ?").bind(ws2.id).fetch_one(&db.pool).await.unwrap();
        assert_eq!(spaces_left, 0);
        assert!(matches!(db.delete_workspace(&a1_none, 1).await, Err(Error::Invalid(_))), "último workspace");
    }

    #[tokio::test]
    async fn editar_y_borrar_comentarios() {
        let (db, a) = setup().await;
        let t = db
            .create_task(&a, NewTask { list_id: Some(1), title: "Con comentarios".into(), ..Default::default() })
            .await
            .unwrap();
        let c = db.add_comment(&a, t.id, NewComment { body: "Original".into() }).await.unwrap();
        assert!(c.edited_at.is_none());
        let edited = db
            .edit_comment(&a, t.id, c.id, NewComment { body: "  Corregido  ".into() })
            .await
            .unwrap();
        assert_eq!(edited.body, "Corregido");
        assert!(edited.edited_at.is_some());
        assert!(matches!(
            db.edit_comment(&a, t.id, c.id, NewComment { body: "   ".into() }).await,
            Err(Error::Invalid(_))
        ));
        // Otro usuario sin acceso a la tarea no puede tocar el comentario.
        let otro = db
            .create_user(NewUser { username: "otro".into(), name: "Otro".into(), password: "contraseña-segura".into() })
            .await
            .unwrap();
        assert!(matches!(
            db.edit_comment(&Actor::user(otro.id), t.id, c.id, NewComment { body: "x".into() }).await,
            Err(Error::NotFound(_))
        ));
        db.delete_comment(&a, t.id, c.id).await.unwrap();
        assert!(db.task_detail(&a, t.id).await.unwrap().comments.is_empty());
    }
}
