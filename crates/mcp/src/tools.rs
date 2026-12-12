//! Herramientas MCP expuestas a los agentes.

use std::collections::{BTreeMap, HashMap};

use orbita_core::*;
use serde_json::{json, Map, Value};

type ToolResult = Result<Value, String>;

const PRIORITY_DESC: &str =
    "Prioridad: 'urgent', 'high', 'normal', 'low' o 'none' (también 1-4, 0 = ninguna).";
const ASSIGNEES_DESC: &str = "Responsables: nombres de usuario, ids, o \"me\" para el usuario del token.";
const RECURRENCE_DESC: &str = "Repetición al completarla: 'daily', 'weekly', 'monthly', 'yearly', \
o {\"freq\": \"weekly\", \"interval\": 2}. null la quita.";
const FIELDS_DESC: &str = "Campos personalizados por nombre (ver list_spaces): {\"Cliente\": \"Acme\", \
\"Horas\": 3}. Las opciones de selección van por nombre; null borra el valor.";

pub fn definitions() -> Vec<Value> {
    let task_props = |extra: Value| -> Value {
        let mut base = json!({
            "title": { "type": "string" },
            "description": { "type": "string", "description": "Markdown permitido" },
            "status": { "type": "string", "description": "Nombre del estado" },
            "priority": { "type": ["string", "integer"], "description": PRIORITY_DESC },
            "start_date": { "type": ["string", "null"], "description": "AAAA-MM-DD; null la borra" },
            "due_date": { "type": ["string", "null"], "description": "AAAA-MM-DD; null la borra" },
            "recurrence": { "type": ["string", "object", "null"], "description": RECURRENCE_DESC },
            "tags": { "type": "array", "items": { "type": "string" } },
            "assignees": { "type": "array", "items": { "type": ["string", "integer"] }, "description": ASSIGNEES_DESC },
            "fields": { "type": "object", "description": FIELDS_DESC }
        });
        if let (Some(b), Some(e)) = (base.as_object_mut(), extra.as_object()) {
            for (k, v) in e {
                b.insert(k.clone(), v.clone());
            }
        }
        base
    };

    vec![
        tool(
            "list_spaces",
            "Devuelve tus espacios con sus carpetas, listas (con estados), campos personalizados y miembros. Llámala primero para orientarte.",
            json!({}),
            &[],
        ),
        tool(
            "create_space",
            "Crea un espacio (agrupa carpetas y listas, p. ej. 'Trabajo' o un proyecto).",
            json!({
                "name": { "type": "string" },
                "color": { "type": "string", "description": "Color hex, p. ej. #3b82f6" }
            }),
            &["name"],
        ),
        tool(
            "create_folder",
            "Crea una carpeta en un espacio para agrupar listas.",
            json!({ "space_id": { "type": "integer" }, "name": { "type": "string" } }),
            &["space_id", "name"],
        ),
        tool(
            "create_list",
            "Crea una lista en un espacio (opcionalmente dentro de una carpeta), con los estados 'Por hacer', 'En progreso' y 'Hecho'.",
            json!({
                "space_id": { "type": "integer" },
                "name": { "type": "string" },
                "folder_id": { "type": "integer" }
            }),
            &["space_id", "name"],
        ),
        tool(
            "list_tasks",
            "Lista o busca tareas. Por defecto excluye las terminadas.",
            json!({
                "list_id": { "type": "integer" },
                "folder_id": { "type": "integer" },
                "space_id": { "type": "integer" },
                "status": { "type": "string", "description": "Nombre del estado" },
                "assignee": { "type": ["string", "integer"], "description": "Usuario, id o \"me\"" },
                "due_from": { "type": "string", "description": "Vencen desde AAAA-MM-DD" },
                "due_to": { "type": "string", "description": "Vencen hasta AAAA-MM-DD" },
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
            "Devuelve una tarea con descripción, subtareas, comentarios, dependencias, tiempo registrado, actividad y estados disponibles.",
            json!({ "id": { "type": "integer" } }),
            &["id"],
        ),
        tool(
            "create_task",
            "Crea una tarea. Indica list_id, o parent_id para crear una subtarea.",
            task_props(json!({
                "list_id": { "type": "integer" },
                "parent_id": { "type": "integer" }
            })),
            &["title"],
        ),
        tool(
            "update_task",
            "Modifica una tarea. Solo cambian los campos enviados; null borra fechas, recurrencia, padre o un campo personalizado. 'assignees' y 'tags' reemplazan los actuales.",
            task_props(json!({
                "id": { "type": "integer" },
                "list_id": { "type": "integer", "description": "Mover a otra lista" },
                "parent_id": { "type": ["integer", "null"] }
            })),
            &["id"],
        ),
        tool(
            "complete_task",
            "Marca una tarea como terminada (estado 'hecho' de su lista). Si es recurrente, se reabre con la próxima fecha.",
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
        tool(
            "add_dependency",
            "Indica que task_id no puede empezar hasta terminar depends_on (la bloquea).",
            json!({ "task_id": { "type": "integer" }, "depends_on": { "type": "integer" } }),
            &["task_id", "depends_on"],
        ),
        tool(
            "remove_dependency",
            "Quita una dependencia entre dos tareas.",
            json!({ "task_id": { "type": "integer" }, "depends_on": { "type": "integer" } }),
            &["task_id", "depends_on"],
        ),
        tool(
            "start_timer",
            "Inicia el temporizador en una tarea (detiene el que hubiera en marcha).",
            json!({ "task_id": { "type": "integer" } }),
            &["task_id"],
        ),
        tool(
            "stop_timer",
            "Detiene el temporizador en marcha y devuelve el tiempo registrado.",
            json!({}),
            &[],
        ),
        tool(
            "log_time",
            "Registra tiempo dedicado a una tarea sin temporizador.",
            json!({
                "task_id": { "type": "integer" },
                "minutes": { "type": "integer" },
                "note": { "type": "string" },
                "started_at": { "type": "string", "description": "Inicio ISO 8601; por defecto, ahora menos la duración" }
            }),
            &["task_id", "minutes"],
        ),
        tool(
            "get_inbox",
            "Notificaciones del usuario (cambios en sus tareas). Por defecto, solo las no leídas.",
            json!({
                "unread_only": { "type": "boolean", "default": true },
                "mark_read": { "type": "boolean", "default": false, "description": "Marcar como leídas las devueltas" },
                "limit": { "type": "integer", "default": 30 }
            }),
            &[],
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

/// Campos de todos los espacios del usuario, para mostrar valores con nombres.
async fn field_index(db: &Db, who: &Actor) -> Result<HashMap<i64, CustomField>, String> {
    Ok(db
        .tree(who)
        .await
        .map_err(err)?
        .into_iter()
        .flat_map(|s| s.fields)
        .map(|f| (f.id, f))
        .collect())
}

/// `{"3": "opt_a1"}` → `{"Cliente": "Acme"}`.
fn readable_fields(values: &BTreeMap<String, Value>, index: &HashMap<i64, CustomField>) -> Value {
    let mut out = Map::new();
    for (id, v) in values {
        let Some(f) = id.parse().ok().and_then(|id: i64| index.get(&id)) else { continue };
        let shown = match (f.kind, v.as_str()) {
            (FieldKind::Select, Some(opt)) => f
                .options
                .iter()
                .find(|o| o.id == opt)
                .map(|o| json!(o.name))
                .unwrap_or_else(|| v.clone()),
            _ => v.clone(),
        };
        out.insert(f.name.clone(), shown);
    }
    Value::Object(out)
}

/// Tarea con prioridad, responsables y campos legibles para un agente.
fn task_json(t: &Task, index: &HashMap<i64, CustomField>) -> Value {
    let mut v = serde_json::to_value(t).unwrap_or(Value::Null);
    if let Some(o) = v.as_object_mut() {
        o.insert("priority".into(), json!(priority_name(t.priority)));
        o.insert(
            "assignees".into(),
            json!(t.assignees.iter().map(|u| u.username.clone()).collect::<Vec<_>>()),
        );
        o.insert("fields".into(), readable_fields(&t.fields, index));
    }
    v
}

async fn resolve_user(db: &Db, who: &Actor, v: &Value) -> Result<i64, String> {
    match v {
        Value::Number(n) => n.as_i64().ok_or_else(|| "usuario no válido".to_string()),
        Value::String(s) if s.trim().eq_ignore_ascii_case("me") || s.trim().eq_ignore_ascii_case("yo") => {
            Ok(who.user_id)
        }
        Value::String(s) => db
            .find_user(s.trim().trim_start_matches('@'))
            .await
            .map_err(err)?
            .map(|u| u.id)
            .ok_or_else(|| format!("no existe el usuario '{s}'")),
        _ => Err("usuario no válido".into()),
    }
}

async fn opt_assignees(db: &Db, who: &Actor, a: &Map<String, Value>) -> Result<Option<Vec<i64>>, String> {
    match a.get("assignees") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(items)) => {
            let mut ids = Vec::new();
            for item in items {
                ids.push(resolve_user(db, who, item).await?);
            }
            Ok(Some(ids))
        }
        Some(single) => Ok(Some(vec![resolve_user(db, who, single).await?])),
    }
}

fn parse_recurrence(v: &Value) -> Result<Option<Recurrence>, String> {
    let freq = |s: &str| -> Result<Freq, String> {
        match s.trim().to_lowercase().as_str() {
            "daily" | "diaria" | "diario" | "day" => Ok(Freq::Daily),
            "weekly" | "semanal" | "week" => Ok(Freq::Weekly),
            "monthly" | "mensual" | "month" => Ok(Freq::Monthly),
            "yearly" | "anual" | "year" | "annually" => Ok(Freq::Yearly),
            other => Err(format!("frecuencia desconocida '{other}'. {RECURRENCE_DESC}")),
        }
    };
    match v {
        Value::Null => Ok(None),
        Value::String(s) if s.trim().is_empty() || s.trim().eq_ignore_ascii_case("none") => Ok(None),
        Value::String(s) => Ok(Some(Recurrence { freq: freq(s)?, interval: 1 })),
        Value::Object(o) => {
            let f = o.get("freq").and_then(Value::as_str).ok_or("falta 'freq' en recurrence")?;
            let interval = o.get("interval").and_then(Value::as_u64).unwrap_or(1).clamp(1, 365) as u32;
            Ok(Some(Recurrence { freq: freq(f)?, interval }))
        }
        _ => Err(format!("recurrence no válida. {RECURRENCE_DESC}")),
    }
}

fn opt_fields(a: &Map<String, Value>) -> Result<Option<BTreeMap<String, Value>>, String> {
    match a.get("fields") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(o)) => Ok(Some(o.iter().map(|(k, v)| (k.clone(), v.clone())).collect())),
        Some(_) => Err(format!("'fields' debe ser un objeto. {FIELDS_DESC}")),
    }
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
                        "folders": s.folders.iter().map(|f| json!({ "id": f.id, "name": f.name })).collect::<Vec<_>>(),
                        "lists": s.lists.iter().map(|l| json!({
                            "id": l.list.id,
                            "name": l.list.name,
                            "folder_id": l.list.folder_id,
                            "statuses": l.statuses.iter().map(|st| json!({
                                "id": st.id, "name": st.name, "done": st.is_done
                            })).collect::<Vec<_>>(),
                        })).collect::<Vec<_>>(),
                        "fields": s.fields.iter().map(|f| json!({
                            "name": f.name,
                            "kind": f.kind,
                            "options": f.options.iter().map(|o| o.name.clone()).collect::<Vec<_>>(),
                        })).collect::<Vec<_>>(),
                        "members": s.members.iter().map(|m| json!({ "username": m.username, "name": m.name })).collect::<Vec<_>>(),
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

        "create_folder" => to_value(
            db.create_folder(who, NewFolder {
                space_id: req_i64(a, "space_id")?,
                name: req_str(a, "name")?,
            })
            .await,
        ),

        "create_list" => to_value(
            db.create_list(who, NewList {
                space_id: req_i64(a, "space_id")?,
                name: req_str(a, "name")?,
                folder_id: opt_i64(a, "folder_id")?,
            })
            .await,
        ),

        "list_tasks" => {
            let status = opt_str(a, "status")?;
            let assignee_id = match a.get("assignee") {
                None | Some(Value::Null) => None,
                Some(v) => Some(resolve_user(db, who, v).await?),
            };
            let filter = TaskFilter {
                list_id: opt_i64(a, "list_id")?,
                folder_id: opt_i64(a, "folder_id")?,
                space_id: opt_i64(a, "space_id")?,
                parent_id: opt_i64(a, "parent_id")?,
                assignee_id,
                due_from: opt_str(a, "due_from")?,
                due_to: opt_str(a, "due_to")?,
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
            let index = field_index(db, who).await?;
            // Versión compacta: sin descripción para ahorrar contexto.
            let compact: Vec<Value> = tasks
                .iter()
                .map(|t| {
                    let mut v = json!({
                        "id": t.id,
                        "title": t.title,
                        "list_id": t.list_id,
                        "list": t.list_name,
                        "parent_id": t.parent_id,
                        "status": t.status_name,
                        "done": t.is_done,
                        "priority": priority_name(t.priority),
                        "start_date": t.start_date,
                        "due_date": t.due_date,
                        "tags": t.tags,
                        "assignees": t.assignees.iter().map(|u| u.username.clone()).collect::<Vec<_>>(),
                        "subtasks": t.subtask_count,
                    });
                    let o = v.as_object_mut().expect("objeto");
                    if t.blocked {
                        o.insert("blocked".into(), json!(true));
                    }
                    if t.recurrence.is_some() {
                        o.insert("recurrence".into(), json!(t.recurrence));
                    }
                    if !t.fields.is_empty() {
                        o.insert("fields".into(), readable_fields(&t.fields, &index));
                    }
                    v
                })
                .collect();
            Ok(json!({ "count": compact.len(), "tasks": compact }))
        }

        "get_task" => {
            let detail = db.task_detail(who, req_i64(a, "id")?).await.map_err(err)?;
            let index = field_index(db, who).await?;
            let mut v = serde_json::to_value(&detail).map_err(|e| e.to_string())?;
            if let Some(o) = v.as_object_mut() {
                if let Value::Object(task) = task_json(&detail.task, &index) {
                    for key in ["priority", "assignees", "fields"] {
                        if let Some(x) = task.get(key) {
                            o.insert(key.into(), x.clone());
                        }
                    }
                }
                o.insert(
                    "subtasks".into(),
                    json!(detail.subtasks.iter().map(|t| task_json(t, &index)).collect::<Vec<_>>()),
                );
            }
            Ok(v)
        }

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
            let recurrence = match a.get("recurrence") {
                Some(v) => parse_recurrence(v)?,
                None => None,
            };
            let task = db
                .create_task(who, NewTask {
                    list_id,
                    parent_id,
                    title: req_str(a, "title")?,
                    description: opt_str(a, "description")?,
                    status_id,
                    priority: opt_priority(a)?,
                    start_date: opt_str(a, "start_date")?,
                    due_date: opt_str(a, "due_date")?,
                    recurrence,
                    tags: opt_tags(a)?,
                    assignees: opt_assignees(db, who, a).await?,
                    fields: opt_fields(a)?,
                })
                .await
                .map_err(err)?;
            Ok(task_json(&task, &field_index(db, who).await?))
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
            let recurrence = match a.get("recurrence") {
                Some(v) => Some(parse_recurrence(v)?),
                None => None,
            };
            let patch = TaskPatch {
                title: opt_str(a, "title")?,
                description: opt_str(a, "description")?,
                status_id,
                priority: opt_priority(a)?,
                start_date: nullable_str(a, "start_date")?,
                due_date: nullable_str(a, "due_date")?,
                recurrence,
                tags: opt_tags(a)?,
                assignees: opt_assignees(db, who, a).await?,
                fields: opt_fields(a)?,
                position: None,
                list_id,
                parent_id: nullable_i64(a, "parent_id")?,
            };
            let task = db.update_task(who, id, patch).await.map_err(err)?;
            Ok(task_json(&task, &field_index(db, who).await?))
        }

        "complete_task" => {
            let task = db.complete_task(who, req_i64(a, "id")?).await.map_err(err)?;
            Ok(task_json(&task, &field_index(db, who).await?))
        }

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

        "add_dependency" => {
            let (task_id, depends_on) = (req_i64(a, "task_id")?, req_i64(a, "depends_on")?);
            db.add_dependency(who, task_id, depends_on).await.map_err(err)?;
            Ok(json!({ "task_id": task_id, "blocked_by": depends_on }))
        }

        "remove_dependency" => {
            let (task_id, depends_on) = (req_i64(a, "task_id")?, req_i64(a, "depends_on")?);
            db.remove_dependency(who, task_id, depends_on).await.map_err(err)?;
            Ok(json!({ "task_id": task_id, "removed": depends_on }))
        }

        "start_timer" => to_value(db.start_timer(who, req_i64(a, "task_id")?).await),

        "stop_timer" => match db.stop_timer(who).await.map_err(err)? {
            Some(entry) => to_value(Ok(entry)),
            None => Ok(json!({ "stopped": false, "message": "no había ningún temporizador en marcha" })),
        },

        "log_time" => to_value(
            db.add_time_entry(
                who,
                req_i64(a, "task_id")?,
                NewTimeEntry {
                    started_at: opt_str(a, "started_at")?,
                    minutes: req_i64(a, "minutes")?,
                    note: opt_str(a, "note")?.unwrap_or_default(),
                },
            )
            .await,
        ),

        "get_inbox" => {
            let unread_only = opt_bool(a, "unread_only")?.unwrap_or(true);
            let limit = opt_i64(a, "limit")?.unwrap_or(30);
            let items = db.inbox(who, unread_only, limit).await.map_err(err)?;
            if opt_bool(a, "mark_read")?.unwrap_or(false) {
                let ids: Vec<i64> = items.iter().map(|n| n.id).collect();
                db.mark_read(who, Some(&ids)).await.map_err(err)?;
            }
            Ok(json!({ "count": items.len(), "notifications": items }))
        }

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
