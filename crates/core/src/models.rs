use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub const PRIORITY_NONE: i64 = 0;
pub const PRIORITY_MAX: i64 = 4;

// ---------- Usuarios y acceso ----------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub name: String,
    pub is_admin: bool,
    pub created_at: String,
    /// `false`: persona sin acceso (importada); aparece en tareas pero no puede entrar.
    pub can_login: bool,
}

pub const IMPORT_VIA: &str = "Importación";

/// Quién hace una operación: un usuario, directamente (interfaz) o a través de un agente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    pub user_id: i64,
    /// Nombre del agente o token (p. ej. "mi agente"); `None` = la interfaz.
    pub via: Option<String>,
    /// Límites del token con el que actúa (sin límites en la interfaz).
    pub scope: Scope,
    /// Workspace seleccionado (`None` = sin filtro, solo para tareas internas y pruebas).
    pub workspace_id: Option<i64>,
}

/// Límites de un token. El núcleo aplica `spaces`; `read_only` lo aplican la API (solo
/// lecturas) y el MCP (solo herramientas de consulta).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scope {
    #[serde(default)]
    pub read_only: bool,
    /// Espacios a los que da acceso; `None` = todos los del usuario.
    #[serde(default)]
    pub spaces: Option<Vec<i64>>,
}

impl Scope {
    /// Tiene algún límite (no puede gestionar la cuenta ni crear otros tokens).
    pub fn is_limited(&self) -> bool {
        self.read_only || self.spaces.is_some()
    }

    pub fn allows_space(&self, space_id: i64) -> bool {
        self.spaces.as_ref().is_none_or(|s| s.contains(&space_id))
    }

    /// Condición SQL extra para limitar `column` a los espacios permitidos (vacía si no hay
    /// límite). Los ids son enteros, así que se pueden escribir en la consulta sin riesgo.
    pub fn space_sql(&self, column: &str) -> String {
        match &self.spaces {
            None => String::new(),
            Some(ids) if ids.is_empty() => " AND 0".into(),
            Some(ids) => {
                let list: Vec<String> = ids.iter().map(i64::to_string).collect();
                format!(" AND {column} IN ({})", list.join(","))
            }
        }
    }
}

impl Actor {
    pub fn user(user_id: i64) -> Self {
        Actor { user_id, via: None, scope: Scope::default(), workspace_id: None }
    }

    pub fn via(user_id: i64, agent: impl Into<String>) -> Self {
        Actor { user_id, via: Some(agent.into()), scope: Scope::default(), workspace_id: None }
    }

    /// Selecciona el workspace en el que se hace la operación (aislamiento entre workspaces).
    pub fn in_workspace(mut self, workspace_id: Option<i64>) -> Self {
        self.workspace_id = workspace_id;
        self
    }

    /// Condición SQL para una columna `workspace_id` (vacía si no hay workspace seleccionado).
    pub fn workspace_id_sql(&self, column: &str) -> String {
        match self.workspace_id {
            None => String::new(),
            Some(id) => format!(" AND {column} = {id}"),
        }
    }

    /// Condición SQL para una columna `space_id`: la restringe a los espacios del workspace.
    pub fn workspace_space_sql(&self, column: &str) -> String {
        match self.workspace_id {
            None => String::new(),
            Some(id) => format!(" AND {column} IN (SELECT id FROM spaces WHERE workspace_id = {id})"),
        }
    }

    /// Para importaciones: firma «vía Importación: <origen>», no dispara automatizaciones ni
    /// crea notificaciones (serían cientos).
    pub fn importing(&self, source: &str) -> Self {
        Actor { via: Some(format!("{IMPORT_VIA}: {source}")), ..self.clone() }
    }

    pub fn is_importing(&self) -> bool {
        self.via.as_deref().is_some_and(|v| v.starts_with(IMPORT_VIA))
    }

    pub fn with_scope(mut self, scope: Scope) -> Self {
        self.scope = scope;
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Owner,
    Editor,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Owner => "owner",
            Role::Editor => "editor",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "owner" => Some(Role::Owner),
            "editor" => Some(Role::Editor),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkspaceRole {
    Owner,
    Admin,
    Member,
}

impl WorkspaceRole {
    pub fn as_str(self) -> &'static str {
        match self {
            WorkspaceRole::Owner => "owner",
            WorkspaceRole::Admin => "admin",
            WorkspaceRole::Member => "member",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "owner" => Some(WorkspaceRole::Owner),
            "admin" => Some(WorkspaceRole::Admin),
            "member" => Some(WorkspaceRole::Member),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewUser {
    pub username: String,
    pub name: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionInfo {
    /// Primeros 16 caracteres del hash; nunca el valor de la cookie.
    pub id: String,
    pub user_agent: String,
    pub created_at: String,
    pub last_seen_at: String,
    pub current: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TokenInfo {
    pub id: i64,
    pub name: String,
    /// Comienzo del token, para reconocerlo (`ely_1a2b…`).
    pub prefix: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub last_used_ip: Option<String>,
    pub last_used_agent: Option<String>,
    pub read_only: bool,
    /// Espacios permitidos; `None` = todos.
    pub space_ids: Option<Vec<i64>>,
    pub expires_at: Option<String>,
}

impl TokenInfo {
    pub fn scope(&self) -> Scope {
        Scope { read_only: self.read_only, spaces: self.space_ids.clone() }
    }
}

/// Datos para crear un token.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewToken {
    pub name: String,
    #[serde(default)]
    pub read_only: bool,
    /// Solo estos espacios (`None` = todos).
    #[serde(default)]
    pub space_ids: Option<Vec<i64>>,
    /// Caduca a los N días (`None` = nunca).
    #[serde(default)]
    pub expires_in_days: Option<i64>,
}

/// Un token válido: su usuario y cómo puede actuar.
#[derive(Debug, Clone)]
pub struct TokenAuth {
    pub user: User,
    pub actor: Actor,
}

#[derive(Debug, Clone, Serialize)]
pub struct CreatedToken {
    #[serde(flatten)]
    pub info: TokenInfo,
    /// Se muestra una sola vez.
    pub secret: String,
}

// ---------- Workspaces ----------

/// Entorno de trabajo de nivel superior: agrupa espacios. Nada se mezcla entre workspaces.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Workspace {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub created_at: String,
}

/// Workspace junto al rol del usuario que consulta (para el selector de workspaces).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct WorkspaceInfo {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub created_at: String,
    pub role: String,
    /// Permisos efectivos del usuario en este workspace (claves del catálogo).
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewWorkspace {
    pub name: String,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct WorkspacePatch {
    pub name: Option<String>,
    pub color: Option<String>,
}

// ---------- Espacios, listas, estados ----------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Space {
    pub id: i64,
    pub workspace_id: i64,
    pub name: String,
    pub color: String,
    pub position: f64,
    pub created_at: String,
    /// Indicaciones que reciben los agentes al trabajar en este espacio.
    pub agent_instructions: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Folder {
    pub id: i64,
    pub space_id: i64,
    pub name: String,
    pub position: f64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct List {
    pub id: i64,
    pub space_id: i64,
    pub name: String,
    pub position: f64,
    pub created_at: String,
    /// Carpeta que la contiene, o `None` si está directamente en el espacio.
    pub folder_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Status {
    pub id: i64,
    pub list_id: i64,
    pub name: String,
    pub color: String,
    pub position: f64,
    pub is_done: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListTree {
    #[serde(flatten)]
    pub list: List,
    pub statuses: Vec<Status>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpaceTree {
    #[serde(flatten)]
    pub space: Space,
    /// Rol del usuario que consulta.
    pub role: Role,
    pub folders: Vec<Folder>,
    /// Todas las listas del espacio; las de una carpeta llevan `folder_id`.
    pub lists: Vec<ListTree>,
    pub fields: Vec<CustomField>,
    pub members: Vec<Member>,
}

/// Miembro de un espacio (para elegir responsables).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Member {
    pub id: i64,
    pub username: String,
    pub name: String,
    pub role: String,
    /// `false`: persona sin acceso (importada).
    pub can_login: bool,
}

/// Usuario mencionado en una tarea (responsable).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct UserRef {
    pub id: i64,
    pub username: String,
    pub name: String,
}

// ---------- Recurrencia ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

/// Al completar una tarea recurrente, vuelve a abrirse con las fechas desplazadas (`reopen`) o se
/// crea una copia con las fechas siguientes y la terminada queda como está (`copy`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recurrence {
    pub freq: Freq,
    #[serde(default = "one")]
    pub interval: u32,
    #[serde(default, skip_serializing_if = "RecurMode::is_reopen")]
    pub mode: RecurMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecurMode {
    /// Se reabre la misma tarea.
    #[default]
    Reopen,
    /// Se crea una copia (con sus subtareas) y la terminada queda en el historial.
    Copy,
}

impl RecurMode {
    pub fn is_reopen(&self) -> bool {
        *self == RecurMode::Reopen
    }
}

fn one() -> u32 {
    1
}

// ---------- Campos personalizados ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    #[default]
    Text,
    Number,
    Date,
    Select,
    Checkbox,
    Url,
    Person,
    Relation,
}

impl FieldKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FieldKind::Text => "text",
            FieldKind::Number => "number",
            FieldKind::Date => "date",
            FieldKind::Select => "select",
            FieldKind::Checkbox => "checkbox",
            FieldKind::Url => "url",
            FieldKind::Person => "person",
            FieldKind::Relation => "relation",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        serde_json::from_value(serde_json::Value::String(s.to_lowercase())).ok()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldOption {
    /// Id estable de la opción (el valor guardado en las tareas).
    #[serde(default)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CustomField {
    pub id: i64,
    pub space_id: i64,
    pub name: String,
    pub kind: FieldKind,
    pub options: Vec<FieldOption>,
    pub position: f64,
    /// Solo para las tareas de esta lista, o de las listas de esta carpeta; sin ninguna, para
    /// todo el espacio.
    pub list_id: Option<i64>,
    pub folder_id: Option<i64>,
}

impl CustomField {
    /// ¿Se usa en las tareas de esta lista (que está en esa carpeta)?
    pub fn applies_to(&self, list_id: i64, folder_id: Option<i64>) -> bool {
        match (self.list_id, self.folder_id) {
            (Some(l), _) => l == list_id,
            (None, Some(f)) => Some(f) == folder_id,
            (None, None) => true,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewField {
    pub name: String,
    pub kind: FieldKind,
    #[serde(default)]
    pub options: Vec<FieldOption>,
    /// Solo para esta lista (o esta carpeta); sin ellas, para todo el espacio.
    #[serde(default)]
    pub list_id: Option<i64>,
    #[serde(default)]
    pub folder_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FieldPatch {
    pub name: Option<String>,
    /// Reemplaza las opciones (las que conservan su `id` mantienen los valores).
    pub options: Option<Vec<FieldOption>>,
    pub position: Option<f64>,
    /// Cambiar el ámbito: `null` = todo el espacio.
    #[serde(default, deserialize_with = "double_option")]
    pub list_id: Option<Option<i64>>,
    #[serde(default, deserialize_with = "double_option")]
    pub folder_id: Option<Option<i64>>,
}

// ---------- Tareas ----------

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct TaskRow {
    pub id: i64,
    pub list_id: i64,
    pub list_name: String,
    pub space_id: i64,
    pub parent_id: Option<i64>,
    pub status_id: i64,
    pub status_name: String,
    pub status_color: String,
    pub is_done: bool,
    pub title: String,
    pub description: String,
    pub priority: i64,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub recurrence: Option<String>,
    pub tags: String,
    pub sprint_id: Option<i64>,
    pub points: Option<f64>,
    pub completed_at: Option<String>,
    pub position: f64,
    pub subtask_count: i64,
    pub blocked_by_open: i64,
    pub time_spent: i64,
    pub created_at: String,
    pub updated_at: String,
    pub created_by_name: Option<String>,
    pub updated_by_name: Option<String>,
    pub created_via: Option<String>,
    pub updated_via: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Task {
    pub id: i64,
    pub list_id: i64,
    pub list_name: String,
    pub space_id: i64,
    pub parent_id: Option<i64>,
    pub status_id: i64,
    pub status_name: String,
    pub status_color: String,
    pub is_done: bool,
    pub title: String,
    pub description: String,
    pub priority: i64,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub recurrence: Option<Recurrence>,
    pub tags: Vec<String>,
    pub sprint_id: Option<i64>,
    /// Puntos de esfuerzo (sprints).
    pub points: Option<f64>,
    /// Cuándo se completó (o `None` si está abierta).
    pub completed_at: Option<String>,
    pub assignees: Vec<UserRef>,
    /// Valores de campos personalizados por id de campo (como texto: `{"3": "opt_a1"}`).
    pub fields: BTreeMap<String, Value>,
    pub position: f64,
    pub subtask_count: i64,
    /// Tiene dependencias sin terminar.
    pub blocked: bool,
    /// Tiempo registrado, en segundos (incluye el temporizador en marcha).
    pub time_spent: i64,
    pub created_at: String,
    pub updated_at: String,
    /// Nombre de quien la creó / cambió por última vez.
    pub created_by_name: Option<String>,
    pub updated_by_name: Option<String>,
    /// Agente a través del cual se hizo (`None` = la interfaz).
    pub created_via: Option<String>,
    pub updated_via: Option<String>,
}

impl From<TaskRow> for Task {
    fn from(r: TaskRow) -> Self {
        Task {
            id: r.id,
            list_id: r.list_id,
            list_name: r.list_name,
            space_id: r.space_id,
            parent_id: r.parent_id,
            status_id: r.status_id,
            status_name: r.status_name,
            status_color: r.status_color,
            is_done: r.is_done,
            title: r.title,
            description: r.description,
            priority: r.priority,
            start_date: r.start_date,
            due_date: r.due_date,
            recurrence: r.recurrence.and_then(|s| serde_json::from_str(&s).ok()),
            tags: serde_json::from_str(&r.tags).unwrap_or_default(),
            sprint_id: r.sprint_id,
            points: r.points,
            completed_at: r.completed_at,
            assignees: Vec::new(),
            fields: BTreeMap::new(),
            position: r.position,
            subtask_count: r.subtask_count,
            blocked: r.blocked_by_open > 0,
            time_spent: r.time_spent,
            created_at: r.created_at,
            updated_at: r.updated_at,
            created_by_name: r.created_by_name,
            updated_by_name: r.updated_by_name,
            created_via: r.created_via,
            updated_via: r.updated_via,
        }
    }
}

/// Referencia breve a otra tarea (dependencias).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TaskRef {
    pub id: i64,
    pub title: String,
    pub list_id: i64,
    pub status_name: String,
    pub status_color: String,
    pub is_done: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Comment {
    pub id: i64,
    pub task_id: i64,
    /// Nombre visible del autor.
    pub author: String,
    pub user_id: Option<i64>,
    /// Agente a través del cual se escribió (`None` = la interfaz).
    pub via: Option<String>,
    pub body: String,
    pub created_at: String,
    /// Cuándo se editó por última vez (`None` si no se ha editado).
    pub edited_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskDetail {
    #[serde(flatten)]
    pub task: Task,
    pub subtasks: Vec<Task>,
    pub comments: Vec<Comment>,
    /// Estados disponibles en la lista de la tarea.
    pub statuses: Vec<Status>,
    /// Tareas que deben terminarse antes que esta.
    pub blocked_by: Vec<TaskRef>,
    /// Tareas que esperan a esta.
    pub blocking: Vec<TaskRef>,
    pub time_entries: Vec<TimeEntry>,
    pub activity: Vec<Activity>,
    /// Docs que mencionan esta tarea.
    pub mentioned_in: Vec<DocRef>,
    /// Recordatorios pendientes del usuario que consulta.
    pub reminders: Vec<Reminder>,
}

// ---------- Tiempo ----------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TimeEntry {
    pub id: i64,
    pub task_id: i64,
    pub task_title: String,
    pub user_id: i64,
    pub user_name: String,
    pub started_at: String,
    /// `None` = temporizador en marcha.
    pub ended_at: Option<String>,
    /// Segundos (hasta ahora, si está en marcha).
    pub duration: i64,
    pub note: String,
    pub via: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewTimeEntry {
    /// Inicio (ISO 8601). Por defecto, ahora menos la duración.
    pub started_at: Option<String>,
    /// Duración en minutos.
    pub minutes: i64,
    #[serde(default)]
    pub note: String,
}

// ---------- Actividad y bandeja de entrada ----------

#[derive(Debug, Clone, Serialize)]
pub struct Activity {
    pub id: i64,
    pub space_id: i64,
    pub task_id: Option<i64>,
    pub task_title: String,
    pub user_name: Option<String>,
    pub via: Option<String>,
    /// task_created, task_updated, task_completed, task_recurred, task_deleted, comment_added…
    pub kind: String,
    pub data: Value,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Notification {
    /// Id de la notificación (para marcarla como leída); `id` es el de la actividad.
    #[serde(rename = "notification_id")]
    pub id: i64,
    pub read: bool,
    #[serde(flatten)]
    pub activity: Activity,
}

// ---------- Vistas guardadas ----------

#[derive(Debug, Clone, Serialize)]
pub struct SavedView {
    pub id: i64,
    pub list_id: i64,
    pub name: String,
    /// list | board | table | calendar
    pub kind: String,
    /// Filtros, orden, agrupación y columnas (los interpreta la interfaz).
    pub config: Value,
    pub position: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewView {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub config: Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ViewPatch {
    pub name: Option<String>,
    pub kind: Option<String>,
    pub config: Option<Value>,
    pub position: Option<f64>,
}

// ---------- Docs ----------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DocRef {
    pub id: i64,
    pub title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocSummary {
    pub id: i64,
    pub space_id: i64,
    /// Doc del que es subpágina.
    pub parent_id: Option<i64>,
    /// Lista en la que está (solo los docs de primer nivel).
    pub list_id: Option<i64>,
    pub title: String,
    pub position: f64,
    pub updated_at: String,
    pub updated_by_name: Option<String>,
    pub updated_via: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Doc {
    #[serde(flatten)]
    pub summary: DocSummary,
    /// Documento del editor (JSON de ProseMirror/TipTap).
    pub content: Value,
    /// El mismo contenido en Markdown (para agentes y exportar).
    pub markdown: String,
    pub created_at: String,
    pub created_by_name: Option<String>,
    pub created_via: Option<String>,
    /// Tareas mencionadas.
    pub mentions: Vec<TaskRef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewDoc {
    pub space_id: i64,
    pub title: String,
    /// JSON del editor, o bien
    pub content: Option<Value>,
    /// Markdown (se convierte).
    pub markdown: Option<String>,
    /// Subpágina de este doc (del mismo espacio).
    #[serde(default)]
    pub parent_id: Option<i64>,
    /// En esta lista (del mismo espacio); las subpáginas van con su doc.
    #[serde(default)]
    pub list_id: Option<i64>,
    /// Estado Yjs (actualización v1 en base64) de un doc escrito sin conexión: el doc se crea con
    /// esa misma historia, así el dispositivo sigue editándolo sin duplicar nada.
    #[serde(default)]
    pub ystate: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct DocPatch {
    pub title: Option<String>,
    pub content: Option<Value>,
    /// Reemplaza el contenido por este Markdown.
    pub markdown: Option<String>,
    /// Añade este Markdown al final.
    pub append_markdown: Option<String>,
    pub position: Option<f64>,
    /// Mover: dentro de otro doc (`null` = al primer nivel) …
    #[serde(default, deserialize_with = "double_option")]
    pub parent_id: Option<Option<i64>>,
    /// … o a una lista (`null` = suelto en el espacio).
    #[serde(default, deserialize_with = "double_option")]
    pub list_id: Option<Option<i64>>,
}

// ---------- Sprints ----------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Sprint {
    pub id: i64,
    pub space_id: i64,
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    pub goal: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewSprint {
    pub name: String,
    pub start_date: String,
    pub end_date: String,
    #[serde(default)]
    pub goal: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SprintPatch {
    pub name: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub goal: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BurnPoint {
    pub date: String,
    /// Puntos (o tareas, si no hay puntos) pendientes al final del día; `None` en días futuros.
    pub remaining: Option<f64>,
    /// Línea ideal.
    pub ideal: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SprintReport {
    #[serde(flatten)]
    pub sprint: Sprint,
    /// "points" si las tareas tienen puntos; si no, "tasks".
    pub unit: String,
    pub total: f64,
    pub done: f64,
    pub total_tasks: i64,
    pub done_tasks: i64,
    pub burndown: Vec<BurnPoint>,
}

// ---------- Automatizaciones ----------

#[derive(Debug, Clone, Serialize)]
pub struct Automation {
    pub id: i64,
    pub space_id: i64,
    pub list_id: Option<i64>,
    pub name: String,
    pub enabled: bool,
    /// `{"event": "status_changed", "to": "Hecho"}`
    pub trigger: Value,
    /// `[{"field": "priority", "op": "is", "value": "urgent"}]`
    pub conditions: Value,
    /// `[{"type": "add_comment", "body": "…"}]`
    pub actions: Value,
    pub run_count: i64,
    pub last_run_at: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewAutomation {
    pub name: String,
    pub list_id: Option<i64>,
    pub trigger: Value,
    #[serde(default)]
    pub conditions: Value,
    pub actions: Value,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AutomationPatch {
    pub name: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub list_id: Option<Option<i64>>,
    pub enabled: Option<bool>,
    pub trigger: Option<Value>,
    pub conditions: Option<Value>,
    pub actions: Option<Value>,
}

// ---------- Recordatorios ----------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Reminder {
    pub id: i64,
    pub task_id: i64,
    pub task_title: String,
    pub user_id: i64,
    pub remind_at: String,
    pub note: String,
    pub sent_at: Option<String>,
    /// Relativo al vencimiento: días antes (0 = el mismo día) y hora (HH:MM).
    pub before_days: Option<i64>,
    pub at_time: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewReminder {
    /// ISO 8601 (con zona horaria), o bien
    #[serde(default)]
    pub remind_at: String,
    /// relativo a la fecha límite: días antes (0 = el mismo día) …
    #[serde(default)]
    pub before_days: Option<i64>,
    /// … a esta hora (HH:MM, por defecto 09:00).
    #[serde(default)]
    pub at_time: Option<String>,
    #[serde(default)]
    pub note: String,
}

// ---------- Plantillas ----------

#[derive(Debug, Clone, Serialize)]
pub struct Template {
    pub id: i64,
    pub space_id: i64,
    /// "task" o "list"
    pub kind: String,
    pub name: String,
    pub data: Value,
    pub created_at: String,
}

// ---------- Paneles ----------

#[derive(Debug, Clone, Serialize)]
pub struct Dashboard {
    pub id: i64,
    pub space_id: i64,
    pub name: String,
    /// `[{"type": "by_status", "title": "…", "list_id": 3}]` (los interpreta la interfaz)
    pub widgets: Value,
    pub position: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct DashboardPatch {
    pub name: Option<String>,
    pub widgets: Option<Value>,
    pub position: Option<f64>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CountBy {
    pub key: String,
    pub label: String,
    pub color: Option<String>,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatsTotals {
    pub open: i64,
    pub done: i64,
    pub overdue: i64,
    pub due_this_week: i64,
    pub points_open: f64,
    pub points_done: f64,
    pub time_seconds: i64,
}

/// Filtros de las estadísticas de un espacio (widgets configurables).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct StatsFilter {
    pub list_id: Option<i64>,
    /// Solo las tareas de esta persona.
    pub assignee: Option<i64>,
    pub tag: Option<String>,
    pub priority: Option<i64>,
    /// Semanas de «completadas por semana» (8 por defecto).
    pub weeks: Option<i64>,
    /// Tiempo registrado de los últimos N días (sin él, todo).
    pub days: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpaceStats {
    pub totals: StatsTotals,
    pub by_status: Vec<CountBy>,
    pub by_priority: Vec<CountBy>,
    pub by_assignee: Vec<CountBy>,
    pub by_list: Vec<CountBy>,
    /// Tareas completadas por semana (las últimas 8; clave = lunes AAAA-MM-DD).
    pub completed_per_week: Vec<CountBy>,
    /// Tiempo registrado por tarea (las 10 con más tiempo; `count` en segundos).
    pub time_by_task: Vec<CountBy>,
    pub overdue: Vec<TaskRef>,
}

// ---------- Entradas ----------

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TaskFilter {
    pub list_id: Option<i64>,
    pub folder_id: Option<i64>,
    pub space_id: Option<i64>,
    pub status_id: Option<i64>,
    pub parent_id: Option<i64>,
    /// Solo tareas asignadas a este usuario.
    pub assignee_id: Option<i64>,
    pub sprint_id: Option<i64>,
    /// Vencen en este rango (AAAA-MM-DD, incluido).
    pub due_from: Option<String>,
    pub due_to: Option<String>,
    /// Solo tareas sin padre.
    #[serde(default)]
    pub top_level: bool,
    /// Texto a buscar en título y descripción.
    pub q: Option<String>,
    /// `None` o `Some(true)` incluye las tareas terminadas.
    pub include_done: Option<bool>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewSpace {
    pub name: String,
    pub color: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SpacePatch {
    pub name: Option<String>,
    pub color: Option<String>,
    pub position: Option<f64>,
    pub agent_instructions: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewFolder {
    pub space_id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FolderPatch {
    pub name: Option<String>,
    pub position: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewList {
    pub space_id: i64,
    pub name: String,
    /// Carpeta (del mismo espacio) donde crearla.
    pub folder_id: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListPatch {
    pub name: Option<String>,
    pub position: Option<f64>,
    pub space_id: Option<i64>,
    /// `null` la saca de su carpeta.
    #[serde(default, deserialize_with = "double_option")]
    pub folder_id: Option<Option<i64>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewStatus {
    pub name: String,
    pub color: Option<String>,
    pub is_done: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct StatusPatch {
    pub name: Option<String>,
    pub color: Option<String>,
    pub is_done: Option<bool>,
    pub position: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewTask {
    /// Obligatorio salvo que se indique `parent_id` (hereda la lista del padre).
    pub list_id: Option<i64>,
    pub parent_id: Option<i64>,
    pub title: String,
    pub description: Option<String>,
    /// Si se omite, se usa el primer estado de la lista.
    pub status_id: Option<i64>,
    pub priority: Option<i64>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub recurrence: Option<Recurrence>,
    pub tags: Option<Vec<String>>,
    pub sprint_id: Option<i64>,
    pub points: Option<f64>,
    /// Ids de usuario (miembros del espacio).
    pub assignees: Option<Vec<i64>>,
    /// Valores de campos personalizados por id de campo.
    pub fields: Option<BTreeMap<String, Value>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status_id: Option<i64>,
    pub priority: Option<i64>,
    /// `null` borra la fecha.
    #[serde(default, deserialize_with = "double_option")]
    pub start_date: Option<Option<String>>,
    #[serde(default, deserialize_with = "double_option")]
    pub due_date: Option<Option<String>>,
    /// `null` quita la recurrencia.
    #[serde(default, deserialize_with = "double_option")]
    pub recurrence: Option<Option<Recurrence>>,
    pub tags: Option<Vec<String>>,
    /// `null` la saca del sprint.
    #[serde(default, deserialize_with = "double_option")]
    pub sprint_id: Option<Option<i64>>,
    /// `null` borra los puntos.
    #[serde(default, deserialize_with = "double_option")]
    pub points: Option<Option<f64>>,
    /// Reemplaza los responsables.
    pub assignees: Option<Vec<i64>>,
    /// Cambia solo los campos indicados; `null` borra el valor.
    pub fields: Option<BTreeMap<String, Value>>,
    pub position: Option<f64>,
    pub list_id: Option<i64>,
    /// `null` convierte la subtarea en tarea principal.
    #[serde(default, deserialize_with = "double_option")]
    pub parent_id: Option<Option<i64>>,
}

impl TaskPatch {
    /// Campos que cambia el parche (los personalizados como `cf:<clave>`).
    pub fn field_names(&self) -> Vec<String> {
        let mut out: Vec<String> = [
            ("title", self.title.is_some()),
            ("description", self.description.is_some()),
            ("status", self.status_id.is_some()),
            ("priority", self.priority.is_some()),
            ("start_date", self.start_date.is_some()),
            ("due_date", self.due_date.is_some()),
            ("recurrence", self.recurrence.is_some()),
            ("tags", self.tags.is_some()),
            ("sprint", self.sprint_id.is_some()),
            ("points", self.points.is_some()),
            ("assignees", self.assignees.is_some()),
            ("position", self.position.is_some()),
            ("list", self.list_id.is_some()),
            ("parent", self.parent_id.is_some()),
        ]
        .iter()
        .filter(|(_, present)| *present)
        .map(|(n, _)| n.to_string())
        .collect();
        if let Some(f) = &self.fields {
            out.extend(f.keys().map(|k| format!("cf:{k}")));
        }
        out
    }

    /// Quita un campo del parche (por el nombre de `field_names`).
    pub fn drop_field(&mut self, name: &str) {
        match name {
            "title" => self.title = None,
            "description" => self.description = None,
            "status" => self.status_id = None,
            "priority" => self.priority = None,
            "start_date" => self.start_date = None,
            "due_date" => self.due_date = None,
            "recurrence" => self.recurrence = None,
            "tags" => self.tags = None,
            "sprint" => self.sprint_id = None,
            "points" => self.points = None,
            "assignees" => self.assignees = None,
            "position" => self.position = None,
            "list" => self.list_id = None,
            "parent" => self.parent_id = None,
            other => {
                if let (Some(key), Some(f)) = (other.strip_prefix("cf:"), self.fields.as_mut()) {
                    f.remove(key);
                    if f.is_empty() {
                        self.fields = None;
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewComment {
    pub body: String,
}

/// Distingue entre campo ausente (`None`) y campo `null` (`Some(None)`).
fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}
