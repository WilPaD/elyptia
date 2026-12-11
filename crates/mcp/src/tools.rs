//! Herramientas MCP expuestas a los agentes.

use orbita_core::*;
use serde_json::{json, Map, Value};

type ToolResult = Result<Value, String>;

const PRIORITY_DESC: &str =
    "Prioridad: 'urgent', 'high', 'normal', 'low' o 'none' (también 1-4, 0 = ninguna).";

pub fn definitions() -> Vec<Value> {
    vec![
        tool(
            "list_spaces",
            "Devuelve todos los espacios con sus listas y los estados de cada lista (ids y nombres). Llámala primero para orientarte.",
            json!({}),
            &[],
        ),
        tool(
            "create_space",
            "Crea un espacio (agrupa listas, p. ej. 'Trabajo' o un proyecto).",
            json!({
                "name": { "type": "string" },
                "color": { "type": "string", "description": "Color hex, p. ej. #3b82f6" }
            }),
            &["name"],
        ),
        tool(
            "create_list",
            "Crea una lista dentro de un espacio, con los estados 'Por hacer', 'En progreso' y 'Hecho'.",
            json!({
                "space_id": { "type": "integer" },
                "name": { "type": "string" }
            }),
            &["space_id", "name"],
        ),
        tool(
            "list_tasks",
            "Lista o busca tareas. Por defecto excluye las terminadas.",
            json!({
                "list_id": { "type": "integer" },
                "space_id": { "type": "integer" },
                "status": { "type": "string", "description": "Nombre del estado" },
                "parent_id": { "type": "integer", "description": "Solo subtareas de esta tarea" },
                "top_level": { "type": "boolean", "description": "Solo tareas sin padre" },
                "query": { "type": "string", "description": "Texto en título o descripción" },
                "include_done": { "type": "boolean", "default": false },
                "limit": { "type": "integer", "default": 100 }
            }),
            &[],
        ),
        tool(
            "get_task",
            "Devuelve una tarea con descripción, subtareas, comentarios y estados disponibles.",
            json!({ "id": { "type": "integer" } }),
            &["id"],
        ),
        tool(
            "create_task",
            "Crea una tarea. Indica list_id, o parent_id para crear una subtarea.",
            json!({
                "list_id": { "type": "integer" },
                "parent_id": { "type": "integer" },
                "title": { "type": "string" },
                "description": { "type": "string", "description": "Markdown permitido" },
                "status": { "type": "string", "description": "Nombre del estado; por defecto el primero" },
                "priority": { "type": ["string", "integer"], "description": PRIORITY_DESC },
                "due_date": { "type": "string", "description": "AAAA-MM-DD" },
                "tags": { "type": "array", "items": { "type": "string" } }
            }),
            &["title"],
        ),
        tool(
            "update_task",
            "Modifica una tarea. Solo cambian los campos enviados. due_date o parent_id a null los borra.",
            json!({
                "id": { "type": "integer" },
                "title": { "type": "string" },
                "description": { "type": "string" },
                "status": { "type": "string", "description": "Nombre del estado" },
                "priority": { "type": ["string", "integer"], "description": PRIORITY_DESC },
                "due_date": { "type": ["string", "null"], "description": "AAAA-MM-DD o null" },
                "tags": { "type": "array", "items": { "type": "string" }, "description": "Reemplaza todas las etiquetas" },
                "list_id": { "type": "integer", "description": "Mover a otra lista" },
                "parent_id": { "type": ["integer", "null"] }
            }),
            &["id"],
        ),
        tool(
            "complete_task",
            "Marca una tarea como terminada (estado 'hecho' de su lista).",
            json!({ "id": { "type": "integer" } }),
            &["id"],
        ),
        tool(
            "delete_task",
            "Elimina una tarea y sus subtareas. Es irreversible.",
            json!({ "id": { "type": "integer" } }),
            &["id"],
        ),
        tool(
            "add_comment",
            "Añade un comentario a una tarea (notas de progreso, decisiones, resultados).",
            json!({
                "task_id": { "type": "integer" },
                "body": { "type": "string", "description": "Markdown permitido. Se firma con tu usuario y el nombre de tu token" }
            }),
            &["task_id", "body"],
        ),
    ]
}

fn tool(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
        }
    })
}

pub async fn call(db: &Db, who: &Actor, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let empty = Map::new();
    let args = params
        .get("arguments")
        .and_then(Value::as_object)
        .unwrap_or(&empty);

    let result = dispatch(db, who, name, args).await;
    let (text, is_error) = match result {
        Ok(v) => (serde_json::to_string_pretty(&v).unwrap_or_default(), false),
        Err(e) => (e, true),
    };
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error,
    })
}

async fn dispatch(db: &Db, who: &Actor, name: &str, a: &Map<String, Value>) -> ToolResult {
    match name {
        "list_spaces" => {
            let tree = db.tree(who).await.map_err(err)?;
            let spaces: Vec<Value> = tree
                .iter()
                .map(|s| {
                    json!({
                        "id": s.space.id,
                        "name": s.space.name,
                        "role": s.role,
                        "agent_instructions": s.space.agent_instructions,
                        "lists": s.lists.iter().map(|l| json!({
                            "id": l.list.id,
                            "name": l.list.name,
                            "statuses": l.statuses.iter().map(|st| json!({
                                "id": st.id, "name": st.name, "done": st.is_done
                            })).collect::<Vec<_>>(),
                        })).collect::<Vec<_>>(),
                    })
                })
                .collect();
            Ok(json!({ "spaces": spaces }))
        }

        "create_space" => to_value(
            db.create_space(who, NewSpace {
                name: req_str(a, "name")?,
                color: opt_str(a, "color")?,
            })
            .await,
        ),

        "create_list" => to_value(
            db.create_list(who, NewList {
                space_id: req_i64(a, "space_id")?,
                name: req_str(a, "name")?,
            })
            .await,
        ),

        "list_tasks" => {
            let status = opt_str(a, "status")?;
            let filter = TaskFilter {
                list_id: opt_i64(a, "list_id")?,
                space_id: opt_i64(a, "space_id")?,
                parent_id: opt_i64(a, "parent_id")?,
                top_level: opt_bool(a, "top_level")?.unwrap_or(false),
                q: opt_str(a, "query")?,
                include_done: Some(opt_bool(a, "include_done")?.unwrap_or(false)),
                limit: Some(opt_i64(a, "limit")?.unwrap_or(100)),
                ..Default::default()
            };
            let mut tasks = db.list_tasks(who, filter).await.map_err(err)?;
            if let Some(status) = status {
                let s = status.trim().to_lowercase();
                tasks.retain(|t| t.status_name.to_lowercase() == s);
            }
            // Versión compacta: sin descripción para ahorrar contexto.
            let compact: Vec<Value> = tasks
                .iter()
                .map(|t| {
                    json!({
                        "id": t.id,
                        "title": t.title,
                        "list_id": t.list_id,
                        "list": t.list_name,
                        "parent_id": t.parent_id,
                        "status": t.status_name,
                        "done": t.is_done,
                        "priority": priority_name(t.priority),
                        "due_date": t.due_date,
                        "tags": t.tags,
                        "subtasks": t.subtask_count,
                    })
                })
                .collect();
            Ok(json!({ "count": compact.len(), "tasks": compact }))
        }

        "get_task" => to_value(db.task_detail(who, req_i64(a, "id")?).await),

        "create_task" => {
            let parent_id = opt_i64(a, "parent_id")?;
            let mut list_id = opt_i64(a, "list_id")?;
            if list_id.is_none() {
                if let Some(p) = parent_id {
                    list_id = Some(db.get_task(who, p).await.map_err(err)?.list_id);
                }
            }
            let status_id = match (opt_str(a, "status")?, list_id) {
                (Some(s), Some(l)) => Some(status_by_name(db, who, l, &s).await?),
                _ => None,
            };
            to_value(
                db.create_task(who, NewTask {
                    list_id,
                    parent_id,
                    title: req_str(a, "title")?,
                    description: opt_str(a, "description")?,
                    status_id,
                    priority: opt_priority(a)?,
                    due_date: opt_str(a, "due_date")?,
                    tags: opt_tags(a)?,
                })
                .await,
            )
        }

        "update_task" => {
            let id = req_i64(a, "id")?;
            let list_id = opt_i64(a, "list_id")?;
            let status_id = match opt_str(a, "status")? {
                Some(s) => {
                    let target_list = match list_id {
                        Some(l) => l,
                        None => db.get_task(who, id).await.map_err(err)?.list_id,
                    };
                    Some(status_by_name(db, who, target_list, &s).await?)
                }
                None => None,
            };
            let patch = TaskPatch {
                title: opt_str(a, "title")?,
                description: opt_str(a, "description")?,
                status_id,
                priority: opt_priority(a)?,
                due_date: nullable_str(a, "due_date")?,
                tags: opt_tags(a)?,
                position: None,
                list_id,
                parent_id: nullable_i64(a, "parent_id")?,
            };
            to_value(db.update_task(who, id, patch).await)
        }

        "complete_task" => to_value(db.complete_task(who, req_i64(a, "id")?).await),

        "delete_task" => {
            let id = req_i64(a, "id")?;
            db.delete_task(who, id).await.map_err(err)?;
            Ok(json!({ "deleted": id }))
        }

        "add_comment" => to_value(
            db.add_comment(who, 
                req_i64(a, "task_id")?,
                NewComment {
                    body: req_str(a, "body")?,
                },
            )
            .await,
        ),

        other => Err(format!("herramienta desconocida: {other}")),
    }
}

// ---------- Auxiliares ----------

fn err(e: Error) -> String {
    e.to_string()
}

fn to_value<T: serde::Serialize>(r: orbita_core::Result<T>) -> ToolResult {
    r.map_err(err)
        .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
}

async fn status_by_name(db: &Db, who: &Actor, list_id: i64, name: &str) -> Result<i64, String> {
    if let Some(s) = db.find_status(who, list_id, name).await.map_err(err)? {
        return Ok(s.id);
    }
    let available: Vec<String> = db
        .statuses(who, list_id)
        .await
        .map_err(err)?
        .into_iter()
        .map(|s| s.name)
        .collect();
    Err(format!(
        "estado '{name}' no existe en la lista {list_id}. Disponibles: {}",
        available.join(", ")
    ))
}

fn priority_name(p: i64) -> &'static str {
    match p {
        1 => "urgent",
        2 => "high",
        3 => "normal",
        4 => "low",
        _ => "none",
    }
}

fn opt_priority(a: &Map<String, Value>) -> Result<Option<i64>, String> {
    match a.get("priority") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_i64()
            .map(Some)
            .ok_or_else(|| "prioridad inválida".to_string()),
        Some(Value::String(s)) => {
            let p = match s.trim().to_lowercase().as_str() {
                "urgent" | "urgente" | "1" => 1,
                "high" | "alta" | "2" => 2,
                "normal" | "medium" | "media" | "3" => 3,
                "low" | "baja" | "4" => 4,
                "none" | "ninguna" | "" | "0" => 0,
                other => return Err(format!("prioridad desconocida '{other}'. {PRIORITY_DESC}")),
            };
            Ok(Some(p))
        }
        Some(_) => Err(format!("prioridad inválida. {PRIORITY_DESC}")),
    }
}

fn req_i64(a: &Map<String, Value>, k: &str) -> Result<i64, String> {
    opt_i64(a, k)?.ok_or_else(|| format!("falta el parámetro '{k}'"))
}

fn opt_i64(a: &Map<String, Value>, k: &str) -> Result<Option<i64>, String> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("'{k}' debe ser un entero")),
        // Algunos clientes envían los números como texto.
        Some(Value::String(s)) => s
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| format!("'{k}' debe ser un entero")),
        Some(_) => Err(format!("'{k}' debe ser un entero")),
    }
}

fn nullable_i64(a: &Map<String, Value>, k: &str) -> Result<Option<Option<i64>>, String> {
    match a.get(k) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(_) => opt_i64(a, k).map(Some),
    }
}

fn req_str(a: &Map<String, Value>, k: &str) -> Result<String, String> {
    opt_str(a, k)?.ok_or_else(|| format!("falta el parámetro '{k}'"))
}

fn opt_str(a: &Map<String, Value>, k: &str) -> Result<Option<String>, String> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("'{k}' debe ser texto")),
    }
}

fn nullable_str(a: &Map<String, Value>, k: &str) -> Result<Option<Option<String>>, String> {
    match a.get(k) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(_) => opt_str(a, k).map(Some),
    }
}

fn opt_bool(a: &Map<String, Value>, k: &str) -> Result<Option<bool>, String> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(Value::String(s)) if s == "true" || s == "false" => Ok(Some(s == "true")),
        Some(_) => Err(format!("'{k}' debe ser booleano")),
    }
}

fn opt_tags(a: &Map<String, Value>) -> Result<Option<Vec<String>>, String> {
    match a.get("tags") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| "las etiquetas deben ser texto".to_string())
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        // Permite "a, b, c"
        Some(Value::String(s)) => Ok(Some(s.split(',').map(|t| t.trim().to_string()).collect())),
        Some(_) => Err("'tags' debe ser una lista de textos".into()),
    }
}
