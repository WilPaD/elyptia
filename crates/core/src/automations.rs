//! Automatizaciones: "cuando pase X (y se cumpla Y), haz Z".
//!
//! - Disparadores: task_created, status_changed (`to`/`from` opcionales), task_completed,
//!   priority_changed (`to` opcional), assignee_added, comment_added.
//! - Condiciones (todas deben cumplirse): priority, status, tag, assignee, due, list, campo
//!   personalizado por nombre.
//! - Acciones: set_status, set_priority, add_assignee, add_tag, set_due_in_days, move_to_list,
//!   add_comment, create_subtask, set_field.
//!
//! Los cambios que hace una automatización quedan firmados "vía Automatización: <nombre>" y
//! no disparan otras automatizaciones (así no hay bucles).

use std::future::Future;
use std::pin::Pin;

use chrono::Duration;
use serde_json::{json, Value};

use crate::db::required_name;
use crate::models::*;
use crate::{Db, Error, Result};

pub const AUTOMATION_VIA: &str = "Automatización";

pub const EVENTS: [&str; 6] = [
    "task_created",
    "status_changed",
    "task_completed",
    "priority_changed",
    "assignee_added",
    "comment_added",
];

pub const ACTIONS: [&str; 9] = [
    "set_status",
    "set_priority",
    "add_assignee",
    "add_tag",
    "set_due_in_days",
    "move_to_list",
    "add_comment",
    "create_subtask",
    "set_field",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutomationEvent {
    TaskCreated,
    StatusChanged,
    TaskCompleted,
    PriorityChanged,
    AssigneeAdded,
    CommentAdded,
}

impl AutomationEvent {
    pub fn key(self) -> &'static str {
        match self {
            AutomationEvent::TaskCreated => "task_created",
            AutomationEvent::StatusChanged => "status_changed",
            AutomationEvent::TaskCompleted => "task_completed",
            AutomationEvent::PriorityChanged => "priority_changed",
            AutomationEvent::AssigneeAdded => "assignee_added",
            AutomationEvent::CommentAdded => "comment_added",
        }
    }
}

/// "urgent"/"urgente"/1 → 1 … "none"/0 → 0.
pub fn parse_priority(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().filter(|p| (0..=4).contains(p)),
        Value::String(s) => match s.trim().to_lowercase().as_str() {
            "urgent" | "urgente" | "1" => Some(1),
            "high" | "alta" | "2" => Some(2),
            "normal" | "media" | "medium" | "3" => Some(3),
            "low" | "baja" | "4" => Some(4),
            "none" | "ninguna" | "sin prioridad" | "0" => Some(0),
            _ => None,
        },
        _ => None,
    }
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())
}

#[derive(sqlx::FromRow)]
struct AutomationRow {
    id: i64,
    space_id: i64,
    list_id: Option<i64>,
    name: String,
    enabled: bool,
    trigger: String,
    conditions: String,
    actions: String,
    run_count: i64,
    last_run_at: Option<String>,
    last_error: Option<String>,
}

impl From<AutomationRow> for Automation {
    fn from(r: AutomationRow) -> Self {
        Automation {
            id: r.id,
            space_id: r.space_id,
            list_id: r.list_id,
            name: r.name,
            enabled: r.enabled,
            trigger: serde_json::from_str(&r.trigger).unwrap_or(Value::Null),
            conditions: serde_json::from_str(&r.conditions).unwrap_or_else(|_| json!([])),
            actions: serde_json::from_str(&r.actions).unwrap_or_else(|_| json!([])),
            run_count: r.run_count,
            last_run_at: r.last_run_at,
            last_error: r.last_error,
        }
    }
}

const SELECT: &str = "SELECT id, space_id, list_id, name, enabled, trigger, conditions, actions, run_count,
       last_run_at, last_error FROM automations";

/// Comprueba la forma de disparador, condiciones y acciones.
fn validate(trigger: &Value, conditions: &Value, actions: &Value) -> Result<()> {
    let event = str_of(trigger, "event").ok_or_else(|| Error::Invalid("falta trigger.event".into()))?;
    if !EVENTS.contains(&event) {
        return Err(Error::Invalid(format!("disparador desconocido '{event}'. Disponibles: {}", EVENTS.join(", "))));
    }
    if !conditions.is_null() && !conditions.is_array() {
        return Err(Error::Invalid("conditions debe ser una lista".into()));
    }
    let list = actions.as_array().filter(|a| !a.is_empty()).ok_or_else(|| Error::Invalid("añade al menos una acción".into()))?;
    if list.len() > 20 {
        return Err(Error::Invalid("máximo 20 acciones".into()));
    }
    for a in list {
        let t = str_of(a, "type").unwrap_or("");
        if !ACTIONS.contains(&t) {
            return Err(Error::Invalid(format!("acción desconocida '{t}'. Disponibles: {}", ACTIONS.join(", "))));
        }
    }
    Ok(())
}

impl Db {
    pub async fn list_automations(&self, a: &Actor, space_id: i64) -> Result<Vec<Automation>> {
        self.require_space(a, space_id).await?;
        let rows: Vec<AutomationRow> = sqlx::query_as(&format!("{SELECT} WHERE space_id = ? ORDER BY id"))
            .bind(space_id)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.into_iter().map(Automation::from).collect())
    }

    async fn require_automation(&self, a: &Actor, id: i64) -> Result<Automation> {
        let row: AutomationRow = sqlx::query_as(&format!("{SELECT} WHERE id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or_else(|| Error::NotFound(format!("automatización {id}")))?;
        self.require_space(a, row.space_id)
            .await
            .map_err(|_| Error::NotFound(format!("automatización {id}")))?;
        Ok(row.into())
    }

    async fn check_list_in_space(&self, a: &Actor, list_id: i64, space_id: i64) -> Result<()> {
        let list = self.get_list(a, list_id).await?;
        if list.space_id != space_id {
            return Err(Error::Invalid("la lista es de otro espacio".into()));
        }
        Ok(())
    }

    pub async fn create_automation(&self, a: &Actor, space_id: i64, new: NewAutomation) -> Result<Automation> {
        self.require_space(a, space_id).await?;
        let name = required_name(&new.name)?;
        let conditions = if new.conditions.is_null() { json!([]) } else { new.conditions };
        validate(&new.trigger, &conditions, &new.actions)?;
        if let Some(l) = new.list_id {
            self.check_list_in_space(a, l, space_id).await?;
        }
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO automations (space_id, list_id, name, enabled, trigger, conditions, actions)
             VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(space_id)
        .bind(new.list_id)
        .bind(name)
        .bind(new.enabled)
        .bind(new.trigger.to_string())
        .bind(conditions.to_string())
        .bind(new.actions.to_string())
        .fetch_one(&self.pool)
        .await?;
        self.require_automation(a, id).await
    }

    pub async fn update_automation(&self, a: &Actor, id: i64, patch: AutomationPatch) -> Result<Automation> {
        let cur = self.require_automation(a, id).await?;
        let name = match patch.name {
            Some(n) => required_name(&n)?,
            None => cur.name,
        };
        let trigger = patch.trigger.unwrap_or(cur.trigger);
        let conditions = patch.conditions.unwrap_or(cur.conditions);
        let actions = patch.actions.unwrap_or(cur.actions);
        validate(&trigger, &conditions, &actions)?;
        let list_id = match patch.list_id {
            Some(Some(l)) => {
                self.check_list_in_space(a, l, cur.space_id).await?;
                Some(l)
            }
            Some(None) => None,
            None => cur.list_id,
        };
        sqlx::query(
            "UPDATE automations SET name = ?, list_id = ?, enabled = ?, trigger = ?, conditions = ?, actions = ?
             WHERE id = ?",
        )
        .bind(name)
        .bind(list_id)
        .bind(patch.enabled.unwrap_or(cur.enabled))
        .bind(trigger.to_string())
        .bind(conditions.to_string())
        .bind(actions.to_string())
        .bind(id)
        .execute(&self.pool)
        .await?;
        self.require_automation(a, id).await
    }

    pub async fn delete_automation(&self, a: &Actor, id: i64) -> Result<()> {
        self.require_automation(a, id).await?;
        sqlx::query("DELETE FROM automations WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ---------- Motor ----------

    /// Ejecuta las automatizaciones del espacio que respondan a `event`.
    /// (Devuelve un futuro en caja porque las acciones vuelven a llamar a `update_task`.)
    pub(crate) fn run_automations<'a>(
        &'a self,
        a: &'a Actor,
        event: AutomationEvent,
        task: &'a Task,
        before: Option<&'a Task>,
    ) -> Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>> {
        Box::pin(async move {
            if a.is_importing() || a.via.as_deref().is_some_and(|v| v.starts_with(AUTOMATION_VIA)) {
                return Ok(());
            }
            let rows: Vec<AutomationRow> = sqlx::query_as(&format!(
                "{SELECT} WHERE space_id = ? AND enabled = 1 AND (list_id IS NULL OR list_id = ?) ORDER BY id"
            ))
            .bind(task.space_id)
            .bind(task.list_id)
            .fetch_all(&self.pool)
            .await?;

            for rule in rows.into_iter().map(Automation::from) {
                if str_of(&rule.trigger, "event") != Some(event.key()) {
                    continue;
                }
                if !self.trigger_matches(&rule.trigger, event, task, before) {
                    continue;
                }
                // La tarea puede haber cambiado por una regla anterior.
                let current = match self.task_raw(task.id).await {
                    Ok(t) => t,
                    Err(_) => return Ok(()), // borrada
                };
                if !self.conditions_match(&rule.conditions, &current, a).await? {
                    continue;
                }
                let actor = Actor::via(a.user_id, format!("{AUTOMATION_VIA}: {}", rule.name));
                let result = self.apply_actions(&actor, &current, &rule.actions).await;
                let error = result.err().map(|e| e.to_string());
                sqlx::query(
                    "UPDATE automations SET run_count = run_count + 1, last_run_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'),
                     last_error = ? WHERE id = ?",
                )
                .bind(&error)
                .bind(rule.id)
                .execute(&self.pool)
                .await?;
            }
            Ok(())
        })
    }

    fn trigger_matches(&self, trigger: &Value, event: AutomationEvent, task: &Task, before: Option<&Task>) -> bool {
        match event {
            AutomationEvent::StatusChanged => {
                let to_ok = str_of(trigger, "to").is_none_or(|to| to.eq_ignore_ascii_case(&task.status_name));
                let from_ok = str_of(trigger, "from")
                    .is_none_or(|from| before.is_some_and(|b| from.eq_ignore_ascii_case(&b.status_name)));
                to_ok && from_ok
            }
            AutomationEvent::PriorityChanged => trigger
                .get("to")
                .filter(|v| !v.is_null())
                .is_none_or(|to| parse_priority(to) == Some(task.priority)),
            _ => true,
        }
    }

    async fn conditions_match(&self, conditions: &Value, task: &Task, a: &Actor) -> Result<bool> {
        let Some(list) = conditions.as_array() else { return Ok(true) };
        for c in list {
            let field = str_of(c, "field").unwrap_or("");
            let op = str_of(c, "op").unwrap_or("is");
            let value = c.get("value").cloned().unwrap_or(Value::Null);
            let negate = matches!(op, "is_not" | "not_has");
            let ok = match field {
                "priority" => parse_priority(&value) == Some(task.priority),
                "status" => value.as_str().is_some_and(|s| s.eq_ignore_ascii_case(&task.status_name)),
                "tag" => value.as_str().is_some_and(|t| task.tags.iter().any(|x| x.eq_ignore_ascii_case(t))),
                "list" => value.as_i64() == Some(task.list_id),
                "assignee" => match op {
                    "empty" => task.assignees.is_empty(),
                    "not_empty" => !task.assignees.is_empty(),
                    _ => {
                        let who = match value.as_str() {
                            Some("me") => Some(a.user_id),
                            Some(u) => self.find_user(u).await?.map(|u| u.id),
                            None => value.as_i64(),
                        };
                        who.is_some_and(|id| task.assignees.iter().any(|x| x.id == id))
                    }
                },
                "due" => match op {
                    "empty" => task.due_date.is_none(),
                    _ => task.due_date.is_some(),
                },
                f if f.starts_with("cf:") => {
                    let name = &f[3..];
                    let fields = self.fields_raw(task.space_id).await?;
                    let Some(def) = fields.iter().find(|x| x.name.eq_ignore_ascii_case(name)) else { return Ok(false) };
                    let current = task.fields.get(&def.id.to_string());
                    match op {
                        "empty" => current.is_none(),
                        "not_empty" => current.is_some(),
                        _ => match self.normalize_field_value(def, &value).await {
                            Ok(Some(v)) => current == Some(&v),
                            _ => false,
                        },
                    }
                }
                _ => true,
            };
            let ok = if matches!(op, "empty" | "not_empty") { ok } else if negate { !ok } else { ok };
            if !ok {
                return Ok(false);
            }
        }
        Ok(true)
    }

    async fn apply_actions(&self, actor: &Actor, task: &Task, actions: &Value) -> Result<()> {
        let Some(list) = actions.as_array() else { return Ok(()) };
        for action in list {
            let t = str_of(action, "type").unwrap_or("");
            // Siempre sobre el estado más reciente de la tarea.
            let task = self.task_raw(task.id).await?;
            match t {
                "set_status" => {
                    let name = str_of(action, "status").ok_or_else(|| Error::Invalid("set_status necesita 'status'".into()))?;
                    let status = self
                        .find_status(actor, task.list_id, name)
                        .await?
                        .ok_or_else(|| Error::Invalid(format!("la lista no tiene el estado '{name}'")))?;
                    self.update_task(actor, task.id, TaskPatch { status_id: Some(status.id), ..Default::default() }).await?;
                }
                "set_priority" => {
                    let p = action
                        .get("priority")
                        .and_then(parse_priority)
                        .ok_or_else(|| Error::Invalid("set_priority necesita 'priority'".into()))?;
                    self.update_task(actor, task.id, TaskPatch { priority: Some(p), ..Default::default() }).await?;
                }
                "add_assignee" => {
                    let who = str_of(action, "user").unwrap_or("me");
                    let id = if who == "me" {
                        actor.user_id
                    } else {
                        self.find_user(who).await?.map(|u| u.id).ok_or_else(|| Error::Invalid(format!("no existe el usuario '{who}'")))?
                    };
                    let mut ids: Vec<i64> = task.assignees.iter().map(|u| u.id).collect();
                    if !ids.contains(&id) {
                        ids.push(id);
                        self.update_task(actor, task.id, TaskPatch { assignees: Some(ids), ..Default::default() }).await?;
                    }
                }
                "add_tag" => {
                    let tag = str_of(action, "tag").ok_or_else(|| Error::Invalid("add_tag necesita 'tag'".into()))?;
                    let mut tags = task.tags.clone();
                    tags.push(tag.to_string());
                    self.update_task(actor, task.id, TaskPatch { tags: Some(tags), ..Default::default() }).await?;
                }
                "set_due_in_days" => {
                    let days = action.get("days").and_then(Value::as_i64).unwrap_or(0).clamp(-3650, 3650);
                    let due = (crate::today() + Duration::days(days)).format("%Y-%m-%d").to_string();
                    // Si el inicio quedara después, se ajusta.
                    let start = task.start_date.as_ref().filter(|s| s.as_str() > due.as_str()).map(|_| None);
                    self.update_task(actor, task.id, TaskPatch { due_date: Some(Some(due)), start_date: start, ..Default::default() })
                        .await?;
                }
                "move_to_list" => {
                    let list_id = action
                        .get("list_id")
                        .and_then(Value::as_i64)
                        .ok_or_else(|| Error::Invalid("move_to_list necesita 'list_id'".into()))?;
                    if list_id != task.list_id {
                        self.update_task(actor, task.id, TaskPatch { list_id: Some(list_id), ..Default::default() }).await?;
                    }
                }
                "add_comment" => {
                    let body = str_of(action, "body").ok_or_else(|| Error::Invalid("add_comment necesita 'body'".into()))?;
                    self.add_comment(actor, task.id, NewComment { body: body.replace("{title}", &task.title) }).await?;
                }
                "create_subtask" => {
                    let title = str_of(action, "title").ok_or_else(|| Error::Invalid("create_subtask necesita 'title'".into()))?;
                    self.create_task(actor, NewTask { parent_id: Some(task.id), title: title.to_string(), ..Default::default() })
                        .await?;
                }
                "set_field" => {
                    let field = str_of(action, "field").ok_or_else(|| Error::Invalid("set_field necesita 'field'".into()))?;
                    let mut map = std::collections::BTreeMap::new();
                    map.insert(field.to_string(), action.get("value").cloned().unwrap_or(Value::Null));
                    self.update_task(actor, task.id, TaskPatch { fields: Some(map), ..Default::default() }).await?;
                }
                other => return Err(Error::Invalid(format!("acción desconocida '{other}'"))),
            }
        }
        Ok(())
    }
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

    fn rule(name: &str, trigger: Value, conditions: Value, actions: Value) -> NewAutomation {
        NewAutomation { name: name.into(), list_id: None, trigger, conditions, actions, enabled: true }
    }

    #[tokio::test]
    async fn al_completar_comenta_y_crea_subtarea() {
        let (db, a) = setup().await;
        db.create_automation(
            &a,
            1,
            rule(
                "Cierre",
                json!({ "event": "task_completed" }),
                json!([]),
                json!([
                    { "type": "add_comment", "body": "Cerrada: {title}" },
                    { "type": "create_subtask", "title": "Revisar resultado" }
                ]),
            ),
        )
        .await
        .unwrap();
        let t = db.create_task(&a, NewTask { list_id: Some(1), title: "Informe".into(), ..Default::default() }).await.unwrap();
        db.complete_task(&a, t.id).await.unwrap();

        let d = db.task_detail(&a, t.id).await.unwrap();
        assert_eq!(d.comments[0].body, "Cerrada: Informe");
        assert_eq!(d.comments[0].via.as_deref(), Some("Automatización: Cierre"));
        assert_eq!(d.subtasks[0].title, "Revisar resultado");
        let autos = db.list_automations(&a, 1).await.unwrap();
        assert_eq!(autos[0].run_count, 1);
        assert_eq!(autos[0].last_error, None);
    }

    #[tokio::test]
    async fn condiciones_y_estado_destino() {
        let (db, a) = setup().await;
        // Al pasar a "En progreso" una tarea urgente: asignarla a mí y etiquetarla
        db.create_automation(
            &a,
            1,
            rule(
                "Urgentes en curso",
                json!({ "event": "status_changed", "to": "en progreso" }),
                json!([{ "field": "priority", "op": "is", "value": "urgente" }]),
                json!([{ "type": "add_assignee", "user": "me" }, { "type": "add_tag", "tag": "foco" }]),
            ),
        )
        .await
        .unwrap();
        let statuses = db.statuses(&a, 1).await.unwrap();
        let urgent = db.create_task(&a, NewTask { list_id: Some(1), title: "A".into(), priority: Some(1), ..Default::default() }).await.unwrap();
        let normal = db.create_task(&a, NewTask { list_id: Some(1), title: "B".into(), priority: Some(3), ..Default::default() }).await.unwrap();
        for t in [&urgent, &normal] {
            db.update_task(&a, t.id, TaskPatch { status_id: Some(statuses[1].id), ..Default::default() }).await.unwrap();
        }
        let urgent = db.get_task(&a, urgent.id).await.unwrap();
        assert_eq!(urgent.tags, vec!["foco"]);
        assert_eq!(urgent.assignees.len(), 1);
        assert!(db.get_task(&a, normal.id).await.unwrap().tags.is_empty());
    }

    #[tokio::test]
    async fn sin_bucles_y_errores_registrados() {
        let (db, a) = setup().await;
        // A: al cambiar de estado, cambia la prioridad. B: al cambiar la prioridad, cambia el estado.
        db.create_automation(&a, 1, rule("A", json!({ "event": "status_changed" }), json!([]), json!([{ "type": "set_priority", "priority": "alta" }])))
            .await
            .unwrap();
        db.create_automation(&a, 1, rule("B", json!({ "event": "priority_changed" }), json!([]), json!([{ "type": "set_status", "status": "Por hacer" }])))
            .await
            .unwrap();
        db.create_automation(&a, 1, rule("Rota", json!({ "event": "task_created" }), json!([]), json!([{ "type": "set_status", "status": "No existe" }])))
            .await
            .unwrap();
        let t = db.create_task(&a, NewTask { list_id: Some(1), title: "x".into(), ..Default::default() }).await.unwrap();
        let st = db.statuses(&a, 1).await.unwrap();
        db.update_task(&a, t.id, TaskPatch { status_id: Some(st[1].id), ..Default::default() }).await.unwrap();
        // A se ejecutó una vez; su cambio de prioridad no disparó B.
        let t = db.get_task(&a, t.id).await.unwrap();
        assert_eq!((t.priority, t.status_name.as_str()), (2, "En progreso"));
        let autos = db.list_automations(&a, 1).await.unwrap();
        assert_eq!(autos.iter().map(|x| x.run_count).collect::<Vec<_>>(), vec![1, 0, 1]);
        assert!(autos[2].last_error.as_deref().unwrap().contains("No existe"));
    }

    #[tokio::test]
    async fn validacion() {
        let (db, a) = setup().await;
        let bad = |t: Value, acts: Value| rule("x", t, json!([]), acts);
        assert!(matches!(db.create_automation(&a, 1, bad(json!({ "event": "volar" }), json!([{ "type": "add_tag", "tag": "x" }]))).await, Err(Error::Invalid(_))));
        assert!(matches!(db.create_automation(&a, 1, bad(json!({ "event": "task_created" }), json!([]))).await, Err(Error::Invalid(_))));
        assert!(matches!(db.create_automation(&a, 1, bad(json!({ "event": "task_created" }), json!([{ "type": "bailar" }]))).await, Err(Error::Invalid(_))));
    }
}
