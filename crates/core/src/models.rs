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
}

/// Quién hace una operación: un usuario, directamente (interfaz) o a través de un agente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    pub user_id: i64,
    /// Nombre del agente o token (p. ej. "Claude Code"); `None` = la interfaz.
    pub via: Option<String>,
}

impl Actor {
    pub fn user(user_id: i64) -> Self {
        Actor { user_id, via: None }
    }

    pub fn via(user_id: i64, agent: impl Into<String>) -> Self {
        Actor { user_id, via: Some(agent.into()) }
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

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct TokenInfo {
    pub id: i64,
    pub name: String,
    /// Comienzo del token, para reconocerlo (`orb_1a2b…`).
    pub prefix: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CreatedToken {
    #[serde(flatten)]
    pub info: TokenInfo,
    /// Se muestra una sola vez.
    pub secret: String,
}

// ---------- Espacios, listas, estados ----------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Space {
    pub id: i64,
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

/// Al completar una tarea recurrente, vuelve a abrirse con las fechas desplazadas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recurrence {
    pub freq: Freq,
    #[serde(default = "one")]
    pub interval: u32,
}

fn one() -> u32 {
    1
}

// ---------- Campos personalizados ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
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
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewField {
    pub name: String,
    pub kind: FieldKind,
    #[serde(default)]
    pub options: Vec<FieldOption>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct FieldPatch {
    pub name: Option<String>,
    /// Reemplaza las opciones (las que conservan su `id` mantienen los valores).
    pub options: Option<Vec<FieldOption>>,
    pub position: Option<f64>,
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
