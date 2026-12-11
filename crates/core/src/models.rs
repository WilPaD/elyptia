use serde::{Deserialize, Deserializer, Serialize};

pub const PRIORITY_NONE: i64 = 0;
pub const PRIORITY_MAX: i64 = 4;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Space {
    pub id: i64,
    pub name: String,
    pub color: String,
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
    pub lists: Vec<ListTree>,
}

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct TaskRow {
    pub id: i64,
    pub list_id: i64,
    pub list_name: String,
    pub parent_id: Option<i64>,
    pub status_id: i64,
    pub status_name: String,
    pub status_color: String,
    pub is_done: bool,
    pub title: String,
    pub description: String,
    pub priority: i64,
    pub due_date: Option<String>,
    pub tags: String,
    pub position: f64,
    pub subtask_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Task {
    pub id: i64,
    pub list_id: i64,
    pub list_name: String,
    pub parent_id: Option<i64>,
    pub status_id: i64,
    pub status_name: String,
    pub status_color: String,
    pub is_done: bool,
    pub title: String,
    pub description: String,
    pub priority: i64,
    pub due_date: Option<String>,
    pub tags: Vec<String>,
    pub position: f64,
    pub subtask_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

impl From<TaskRow> for Task {
    fn from(r: TaskRow) -> Self {
        Task {
            id: r.id,
            list_id: r.list_id,
            list_name: r.list_name,
            parent_id: r.parent_id,
            status_id: r.status_id,
            status_name: r.status_name,
            status_color: r.status_color,
            is_done: r.is_done,
            title: r.title,
            description: r.description,
            priority: r.priority,
            due_date: r.due_date,
            tags: serde_json::from_str(&r.tags).unwrap_or_default(),
            position: r.position,
            subtask_count: r.subtask_count,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Comment {
    pub id: i64,
    pub task_id: i64,
    pub author: String,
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
}

// ---------- Entradas ----------

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TaskFilter {
    pub list_id: Option<i64>,
    pub space_id: Option<i64>,
    pub status_id: Option<i64>,
    pub parent_id: Option<i64>,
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
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewList {
    pub space_id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ListPatch {
    pub name: Option<String>,
    pub position: Option<f64>,
    pub space_id: Option<i64>,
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
    pub due_date: Option<String>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status_id: Option<i64>,
    pub priority: Option<i64>,
    /// `null` borra la fecha.
    #[serde(default, deserialize_with = "double_option")]
    pub due_date: Option<Option<String>>,
    pub tags: Option<Vec<String>>,
    pub position: Option<f64>,
    pub list_id: Option<i64>,
    /// `null` convierte la subtarea en tarea principal.
    #[serde(default, deserialize_with = "double_option")]
    pub parent_id: Option<Option<i64>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NewComment {
    pub author: Option<String>,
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
