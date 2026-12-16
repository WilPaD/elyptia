//! Herramientas MCP expuestas a los agentes.

use std::collections::{BTreeMap, HashMap};

use elyptia_core::*;
use serde_json::{json, Map, Value};

type ToolResult = Result<Value, String>;

const PRIORITY_DESC: &str =
    "Prioridad: 'urgent', 'high', 'normal', 'low' o 'none' (también 1-4, 0 = ninguna).";
const ASSIGNEES_DESC: &str = "Responsables: nombres de usuario, ids, o \"me\" para el usuario del token.";
const RECURRENCE_DESC: &str = "Repetición al completarla: 'daily', 'weekly', 'monthly', 'yearly', \
o {\"freq\": \"weekly\", \"interval\": 2, \"mode\": \"copy\"}. mode: 'reopen' (por defecto, se reabre \
la misma tarea con las fechas siguientes) o 'copy' (queda terminada y se crea una copia con sus \
subtareas). null la quita.";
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
            "fields": { "type": "object", "description": FIELDS_DESC },
            "sprint": { "type": ["string", "integer", "null"], "description": "Sprint por nombre, id o \"current\" (el en curso); null lo quita" },
            "points": { "type": ["number", "null"], "description": "Puntos de esfuerzo" }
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
            "list_workspaces",
            "Devuelve tus workspaces (entornos de trabajo) con su rol. El trabajo actual se selecciona aparte.",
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
            "list_docs",
            "Lista los docs (páginas de texto) de un espacio, o busca por texto.",
            json!({ "space_id": { "type": "integer" }, "query": { "type": "string" } }),
            &[],
        ),
        tool(
            "get_doc",
            "Devuelve un doc en Markdown. Las menciones a tareas aparecen como [@Título](elyptia://task/ID).",
            json!({ "id": { "type": "integer" } }),
            &["id"],
        ),
        tool(
            "create_doc",
            "Crea un doc en un espacio a partir de Markdown (títulos, listas, tareas - [ ], código, citas, enlaces). Para mencionar una tarea: [@Título](elyptia://task/ID). Puede ser una subpágina de otro doc (parent_id) o ir en una lista (list_id).",
            json!({
                "space_id": { "type": "integer" },
                "title": { "type": "string" },
                "markdown": { "type": "string" },
                "parent_id": { "type": "integer", "description": "Doc del que es subpágina" },
                "list_id": { "type": "integer", "description": "Lista en la que está el doc" }
            }),
            &["space_id", "title"],
        ),
        tool(
            "update_doc",
            "Modifica un doc: 'append' añade Markdown al final (por defecto), 'replace' sustituye todo el contenido.",
            json!({
                "id": { "type": "integer" },
                "title": { "type": "string" },
                "markdown": { "type": "string" },
                "mode": { "type": "string", "enum": ["append", "replace"], "default": "append" }
            }),
            &["id"],
        ),
        tool(
            "list_sprints",
            "Sprints de un espacio (el en curso marcado con current).",
            json!({ "space_id": { "type": "integer" } }),
            &["space_id"],
        ),
        tool(
            "create_sprint",
            "Crea un sprint en un espacio. Asigna tareas con update_task (sprint, points).",
            json!({
                "space_id": { "type": "integer" },
                "name": { "type": "string" },
                "start_date": { "type": "string", "description": "AAAA-MM-DD" },
                "end_date": { "type": "string", "description": "AAAA-MM-DD" },
                "goal": { "type": "string" }
            }),
            &["space_id", "name", "start_date", "end_date"],
        ),
        tool(
            "sprint_report",
            "Progreso de un sprint: total, hecho y burndown día a día (puntos, o tareas si no hay puntos).",
            json!({ "id": { "type": "integer" } }),
            &["id"],
        ),
        tool(
            "set_reminder",
            "Programa un recordatorio para el usuario sobre una tarea (llega a su bandeja y, si los tiene configurados, a ntfy/Telegram/escritorio). A una hora concreta (remind_at) o relativo a la fecha límite (before_days y at_time: sigue a la fecha si cambia y se repite con la tarea).",
            json!({
                "task_id": { "type": "integer" },
                "remind_at": { "type": "string", "description": "ISO 8601 con zona horaria, p. ej. 2026-12-20T09:00:00+01:00" },
                "before_days": { "type": "integer", "description": "Días antes de la fecha límite (0 = el mismo día), en lugar de remind_at" },
                "at_time": { "type": "string", "description": "Hora del recordatorio relativo, HH:MM (por defecto 09:00)" },
                "note": { "type": "string" }
            }),
            &["task_id"],
        ),
        tool(
            "list_templates",
            "Plantillas de tareas y de listas de un espacio.",
            json!({ "space_id": { "type": "integer" } }),
            &["space_id"],
        ),
        tool(
            "apply_template",
            "Usa una plantilla: de tarea (indica list_id) o de lista (crea una lista nueva 'name' en space_id).",
            json!({
                "id": { "type": "integer" },
                "list_id": { "type": "integer" },
                "space_id": { "type": "integer" },
                "name": { "type": "string", "description": "Título de la tarea o nombre de la lista nueva" }
            }),
            &["id"],
        ),
        tool(
            "list_automations",
            "Automatizaciones de un espacio (disparador, condiciones, acciones y si fallaron).",
            json!({ "space_id": { "type": "integer" } }),
            &["space_id"],
        ),
        tool(
            "create_automation",
            "Crea una automatización. trigger: {event: task_created|status_changed|task_completed|priority_changed|assignee_added|comment_added, to?}, o por fecha y hora: {event: due_date_arrives, days_before?: N (negativo = después), at?: \"HH:MM\"} o {event: schedule, every: day|week|month|once, weekdays?: [1-7], day_of_month?, date?, at?: \"HH:MM\"} (una programada que cambia tareas necesita condiciones; create_task {title, list_id?, due_in_days?, priority?, assignee?} crea una tarea nueva). conditions: [{field: priority|status|tag|assignee|due|cf:<campo>, op: is|is_not|empty|not_empty, value}]. actions: [{type: set_status|set_priority|add_assignee|add_tag|set_due_in_days|move_to_list|add_comment|create_subtask|set_field|create_task, …}].",
            json!({
                "space_id": { "type": "integer" },
                "name": { "type": "string" },
                "list_id": { "type": "integer", "description": "Solo en esta lista (opcional)" },
                "trigger": { "type": "object" },
                "conditions": { "type": "array" },
                "actions": { "type": "array" }
            }),
            &["space_id", "name", "trigger", "actions"],
        ),
        tool(
            "get_stats",
            "Resumen de un espacio (o lista): abiertas, hechas, vencidas, por estado, prioridad y responsable, completadas por semana y tiempo.",
            json!({
                "space_id": { "type": "integer" },
                "list_id": { "type": "integer" },
                "assignee": { "type": "string", "description": "Solo las tareas de esta persona: \"me\" o un usuario" },
                "tag": { "type": "string" },
                "priority": { "type": ["string", "integer"], "description": PRIORITY_DESC },
                "weeks": { "type": "integer", "description": "Semanas de completadas por semana (8 por defecto)" },
                "days": { "type": "integer", "description": "Tiempo registrado de los últimos N días (sin él, todo)" }
            }),
            &["space_id"],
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
        tool(
            "import_tasks",
            "Importa muchas tareas de una vez, p. ej. al migrar desde ClickUp, Trello, Jira o una hoja de cálculo \
que lees con otra herramienta. Crea las listas, carpetas y estados que falten (por nombre), subtareas, \
responsables (quien no es miembro del espacio queda como persona sin acceso, con su nombre), tiempo \
registrado y comentarios con su autor y fecha originales. No envía notificaciones ni dispara \
automatizaciones. Llama primero con dry_run: true para ver qué hará. Hasta 2000 tareas por llamada; \
las subtareas van en la misma llamada que su padre (parent = key del padre) o, en una llamada \
posterior, con parent_id (el informe devuelve `ids`: key → id en Elyptia). Para no duplicar, no \
repitas una llamada que ya se completó.",
            json!({
                "space_id": { "type": "integer", "description": "Espacio de destino (créalo antes con create_space si quieres uno nuevo)" },
                "list_id": { "type": "integer", "description": "Todas las tareas a esta lista; sin él, cada una a su `list` (se crea si falta; sin `list`, a «Importadas»)" },
                "dry_run": { "type": "boolean", "default": false, "description": "Solo calcular, sin guardar nada" },
                "tasks": { "type": "array", "maxItems": 2000, "items": import_task_schema() }
            }),
            &["space_id", "tasks"],
        ),
    ]
}

/// Esquema de una tarea de `import_tasks` (aparte: `json!` tiene un límite de anidamiento).
fn import_task_schema() -> Value {
    let mut props = json!({
        "key": { "type": "string", "description": "Id en el origen (p. ej. el de ClickUp)" },
        "parent": { "type": "string", "description": "key (o título) de la tarea padre en esta misma llamada" },
        "parent_id": { "type": "integer", "description": "Tarea padre que ya existe en Elyptia" },
        "title": { "type": "string" },
        "description": { "type": "string", "description": "Markdown permitido" },
        "list": { "type": "string", "description": "Nombre de la lista" },
        "folder": { "type": "string", "description": "Carpeta de la lista, si hay que crearla" },
        "status": { "type": "string", "description": "Nombre del estado (se crea en la lista si no existe)" },
        "done": { "type": "boolean" },
        "priority": { "type": ["string", "integer"], "description": PRIORITY_DESC },
        "due_date": { "type": "string", "description": "AAAA-MM-DD (también otros formatos y marcas de tiempo)" },
        "start_date": { "type": "string" },
        "created_at": { "type": "string", "description": "Fecha de creación original" },
        "completed_at": { "type": "string", "description": "Fecha de finalización original (la marca como hecha)" },
        "tags": { "type": "array", "items": { "type": "string" } },
        "assignees": { "type": "array", "items": { "type": "string" }, "description": "Nombres o usuarios" },
        "points": { "type": "number" },
        "sprint": { "type": "string", "description": "Nombre de un sprint existente" },
        "fields": { "type": "object", "description": FIELDS_DESC }
    });
    let time_item = json!({ "type": "object", "required": ["minutes"], "properties": {
        "person": { "type": "string", "description": "Quién; sin él, el primer responsable o tú" },
        "minutes": { "type": "integer" },
        "date": { "type": "string" },
        "note": { "type": "string" }
    } });
    let comment_item = json!({ "type": "object", "required": ["text"], "properties": {
        "author": { "type": "string", "description": "Nombre del autor; sin él, tú" },
        "text": { "type": "string" },
        "date": { "type": "string" }
    } });
    props["time"] = json!({ "type": "array", "description": "Tiempo registrado", "items": time_item });
    props["comments"] = json!({ "type": "array", "items": comment_item });
    json!({ "type": "object", "additionalProperties": false, "required": ["title"], "properties": props })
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

/// Herramientas que solo consultan: las únicas disponibles con un token de solo lectura.
pub const READ_TOOLS: [&str; 12] = [
    "list_spaces",
    "list_workspaces",
    "list_tasks",
    "get_task",
    "list_docs",
    "get_doc",
    "list_sprints",
    "sprint_report",
    "list_templates",
    "list_automations",
    "get_stats",
    "get_inbox",
];

/// ¿Puede este actor usar la herramienta?
pub fn allowed(who: &Actor, name: &str) -> bool {
    if who.scope.read_only && !READ_TOOLS.contains(&name) {
        return false;
    }
    // Con espacios limitados no se crean espacios nuevos.
    !(who.scope.spaces.is_some() && name == "create_space")
}

/// Herramientas que verá este actor.
pub fn definitions_for(who: &Actor) -> Vec<Value> {
    definitions()
        .into_iter()
        .filter(|t| t["name"].as_str().is_some_and(|n| allowed(who, n)))
        .collect()
}

pub async fn call(db: &Db, who: &Actor, params: &Value) -> Value {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let empty = Map::new();
    let args = params
        .get("arguments")
        .and_then(Value::as_object)
        .unwrap_or(&empty);

    let result = if allowed(who, name) {
        dispatch(db, who, name, args).await
    } else if who.scope.read_only {
        Err(format!("el token es de solo lectura: «{name}» no está disponible"))
    } else {
        Err(format!("este token no puede usar «{name}»"))
    };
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
        Value::String(s) => Ok(Some(Recurrence { freq: freq(s)?, interval: 1, mode: RecurMode::Reopen })),
        Value::Object(o) => {
            let f = o.get("freq").and_then(Value::as_str).ok_or("falta 'freq' en recurrence")?;
            let interval = o.get("interval").and_then(Value::as_u64).unwrap_or(1).clamp(1, 365) as u32;
            let mode = match o.get("mode").and_then(Value::as_str).map(|m| m.trim().to_lowercase()) {
                None => RecurMode::Reopen,
                Some(m) if matches!(m.as_str(), "reopen" | "reabrir") => RecurMode::Reopen,
                Some(m) if matches!(m.as_str(), "copy" | "copia" | "copiar") => RecurMode::Copy,
                Some(m) => return Err(format!("modo de repetición desconocido '{m}' (reopen o copy)")),
            };
            Ok(Some(Recurrence { freq: freq(f)?, interval, mode }))
        }
        _ => Err(format!("recurrence no válida. {RECURRENCE_DESC}")),
    }
}

fn opt_f64(a: &Map<String, Value>, k: &str) -> Result<Option<f64>, String> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n.as_f64().map(Some).ok_or_else(|| format!("'{k}' debe ser un número")),
        Some(Value::String(s)) => s.trim().replace(',', ".").parse().map(Some).map_err(|_| format!("'{k}' debe ser un número")),
        Some(_) => Err(format!("'{k}' debe ser un número")),
    }
}

/// Sprint por id, nombre o "current" (el en curso del espacio de la lista).
async fn resolve_sprint(db: &Db, who: &Actor, list_id: Option<i64>, v: &Value) -> Result<i64, String> {
    if let Some(id) = v.as_i64() {
        return Ok(id);
    }
    let name = v.as_str().map(str::trim).ok_or("sprint no válido")?;
    let list_id = list_id.ok_or("indica list_id para elegir el sprint por nombre")?;
    let space_id = db.get_list(who, list_id).await.map_err(err)?.space_id;
    if name.eq_ignore_ascii_case("current") || name.eq_ignore_ascii_case("actual") {
        return db
            .current_sprint(who, space_id)
            .await
            .map_err(err)?
            .map(|s| s.id)
            .ok_or_else(|| "no hay ningún sprint en curso en este espacio".to_string());
    }
    let sprints = db.list_sprints(who, space_id).await.map_err(err)?;
    sprints
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name))
        .map(|s| s.id)
        .ok_or_else(|| {
            let names: Vec<&str> = sprints.iter().map(|s| s.name.as_str()).collect();
            format!("no existe el sprint '{name}'. Disponibles: {}", names.join(", "))
        })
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
                        "workspace_id": s.space.workspace_id,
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

        "list_workspaces" => {
            let list = db.workspace_list(who.user_id).await.map_err(err)?;
            Ok(json!({ "workspaces": list }))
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
                    if let Some(p) = t.points {
                        o.insert("points".into(), json!(p));
                    }
                    if let Some(s) = t.sprint_id {
                        o.insert("sprint_id".into(), json!(s));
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
                    sprint_id: match a.get("sprint") {
                        Some(v) if !v.is_null() => Some(resolve_sprint(db, who, list_id, v).await?),
                        _ => None,
                    },
                    points: opt_f64(a, "points")?,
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
                sprint_id: match a.get("sprint") {
                    None => None,
                    Some(Value::Null) => Some(None),
                    Some(v) => {
                        let target = match list_id {
                            Some(l) => Some(l),
                            None => Some(db.get_task(who, id).await.map_err(err)?.list_id),
                        };
                        Some(Some(resolve_sprint(db, who, target, v).await?))
                    }
                },
                points: match a.get("points") {
                    None => None,
                    Some(Value::Null) => Some(None),
                    Some(_) => Some(opt_f64(a, "points")?),
                },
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

        "list_docs" => to_value(db.list_docs(who, opt_i64(a, "space_id")?, opt_str(a, "query")?.as_deref()).await),

        "get_doc" => {
            let d = db.get_doc(who, req_i64(a, "id")?).await.map_err(err)?;
            Ok(json!({
                "id": d.summary.id,
                "space_id": d.summary.space_id,
                "title": d.summary.title,
                "markdown": d.markdown,
                "mentions": d.mentions,
                "updated_at": d.summary.updated_at,
                "updated_by": d.summary.updated_by_name,
                "updated_via": d.summary.updated_via,
            }))
        }

        "create_doc" => {
            let d = db
                .create_doc(who, NewDoc {
                    space_id: req_i64(a, "space_id")?,
                    title: req_str(a, "title")?,
                    markdown: opt_str(a, "markdown")?,
                    parent_id: opt_i64(a, "parent_id")?,
                    list_id: opt_i64(a, "list_id")?,
                    ..Default::default()
                })
                .await
                .map_err(err)?;
            Ok(json!({ "id": d.summary.id, "title": d.summary.title, "mentions": d.mentions }))
        }

        "update_doc" => {
            let md = opt_str(a, "markdown")?;
            let replace = opt_str(a, "mode")?.as_deref() == Some("replace");
            let patch = DocPatch {
                title: opt_str(a, "title")?,
                markdown: if replace { md.clone() } else { None },
                append_markdown: if replace { None } else { md },
                ..Default::default()
            };
            let d = db.update_doc(who, req_i64(a, "id")?, patch).await.map_err(err)?;
            Ok(json!({ "id": d.summary.id, "title": d.summary.title, "markdown": d.markdown }))
        }

        "list_sprints" => {
            let space_id = req_i64(a, "space_id")?;
            let current = db.current_sprint(who, space_id).await.map_err(err)?.map(|s| s.id);
            let sprints = db.list_sprints(who, space_id).await.map_err(err)?;
            Ok(json!(sprints.iter().map(|s| {
                let mut v = json!(s);
                v["current"] = json!(Some(s.id) == current);
                v
            }).collect::<Vec<_>>()))
        }

        "create_sprint" => to_value(
            db.create_sprint(who, req_i64(a, "space_id")?, NewSprint {
                name: req_str(a, "name")?,
                start_date: req_str(a, "start_date")?,
                end_date: req_str(a, "end_date")?,
                goal: opt_str(a, "goal")?.unwrap_or_default(),
            })
            .await,
        ),

        "sprint_report" => to_value(db.sprint_report(who, req_i64(a, "id")?).await),

        "set_reminder" => to_value(
            db.add_reminder(who, req_i64(a, "task_id")?, NewReminder {
                remind_at: opt_str(a, "remind_at")?.unwrap_or_default(),
                before_days: opt_i64(a, "before_days")?,
                at_time: opt_str(a, "at_time")?,
                note: opt_str(a, "note")?.unwrap_or_default(),
            })
            .await,
        ),

        "list_templates" => {
            let t = db.list_templates(who, req_i64(a, "space_id")?).await.map_err(err)?;
            Ok(json!(t.iter().map(|t| json!({ "id": t.id, "kind": t.kind, "name": t.name })).collect::<Vec<_>>()))
        }

        "apply_template" => to_value(
            db.apply_template(
                who,
                req_i64(a, "id")?,
                opt_i64(a, "list_id")?,
                opt_i64(a, "space_id")?,
                None,
                opt_str(a, "name")?.as_deref(),
            )
            .await,
        ),

        "list_automations" => to_value(db.list_automations(who, req_i64(a, "space_id")?).await),

        "create_automation" => to_value(
            db.create_automation(who, req_i64(a, "space_id")?, NewAutomation {
                name: req_str(a, "name")?,
                list_id: opt_i64(a, "list_id")?,
                trigger: a.get("trigger").cloned().unwrap_or(Value::Null),
                conditions: a.get("conditions").cloned().unwrap_or(Value::Null),
                actions: a.get("actions").cloned().unwrap_or(Value::Null),
                enabled: true,
            })
            .await,
        ),

        "get_stats" => {
            let assignee = match opt_str(a, "assignee")?.as_deref().map(str::trim) {
                None | Some("") => None,
                Some("me") => Some(who.user_id),
                Some(u) => Some(db.find_user(u).await.map_err(err)?.ok_or_else(|| format!("no existe el usuario '{u}'"))?.id),
            };
            let filter = StatsFilter {
                list_id: opt_i64(a, "list_id")?,
                assignee,
                tag: opt_str(a, "tag")?,
                priority: opt_priority(a)?,
                weeks: opt_i64(a, "weeks")?,
                days: opt_i64(a, "days")?,
            };
            to_value(db.space_stats_with(who, req_i64(a, "space_id")?, filter).await)
        }

        "get_inbox" => {
            let unread_only = opt_bool(a, "unread_only")?.unwrap_or(true);
            let limit = opt_i64(a, "limit")?.unwrap_or(30);
            let items = db.inbox(who, unread_only, limit).await.map_err(err)?;
            if opt_bool(a, "mark_read")?.unwrap_or(false) && !who.scope.read_only {
                let ids: Vec<i64> = items.iter().map(|n| n.id).collect();
                db.mark_read(who, Some(&ids)).await.map_err(err)?;
            }
            Ok(json!({ "count": items.len(), "notifications": items }))
        }

        "import_tasks" => {
            let tasks: Vec<csv_import::ImportTask> = serde_json::from_value(a.get("tasks").cloned().unwrap_or(Value::Null))
                .map_err(|e| format!("«tasks» debe ser una lista de tareas ({e})"))?;
            if tasks.len() > 2000 {
                return Err(format!("demasiadas tareas en una llamada ({}; máx. 2000): divídelas", tasks.len()));
            }
            let source = who.via.clone().unwrap_or_else(|| "MCP".into());
            let report = db
                .import_tasks(who, req_i64(a, "space_id")?, opt_i64(a, "list_id")?, tasks, opt_bool(a, "dry_run")?.unwrap_or(false), &source)
                .await
                .map_err(err)?;
            let mut v = serde_json::to_value(&report).map_err(|e| e.to_string())?;
            if let Some(o) = v.as_object_mut() {
                o.remove("columns");
            }
            Ok(v)
        }

        other => Err(format!("herramienta desconocida: {other}")),
    }
}

// ---------- Auxiliares ----------

fn err(e: Error) -> String {
    e.to_string()
}

fn to_value<T: serde::Serialize>(r: elyptia_core::Result<T>) -> ToolResult {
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
