//! Automatizaciones: "cuando pase X (y se cumpla Y), haz Z".
//!
//! - Disparadores: task_created, status_changed (`to`/`from` opcionales), task_completed,
//!   priority_changed (`to` opcional), assignee_added, comment_added.
//! - Por fecha y hora (los revisa el servidor cada poco): due_date_arrives (`days_before`: días
//!   antes de la fecha límite, negativo = después; `at`: hora) y schedule (`every`: day, week con
//!   `weekdays` 1-7, month con `day_of_month`, o once con `date`; `at`: hora). Una programada
//!   aplica sus acciones a las tareas abiertas que cumplan las condiciones, y `create_task` crea
//!   una tarea nueva.
//! - Condiciones (todas deben cumplirse): priority, status, tag, assignee, due, list, campo
//!   personalizado por nombre.
//! - Acciones: set_status, set_priority, add_assignee, add_tag, set_due_in_days, move_to_list,
//!   add_comment, create_subtask, set_field, create_task.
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

pub const EVENTS: [&str; 8] = [
    "task_created",
    "status_changed",
    "task_completed",
    "priority_changed",
    "assignee_added",
    "comment_added",
    "due_date_arrives",
    "schedule",
];

/// Disparadores por fecha y hora (no los dispara un cambio, sino el reloj).
pub const TIME_EVENTS: [&str; 2] = ["due_date_arrives", "schedule"];

pub const ACTIONS: [&str; 10] = [
    "set_status",
    "set_priority",
    "add_assignee",
    "add_tag",
    "set_due_in_days",
    "move_to_list",
    "add_comment",
    "create_subtask",
    "set_field",
    "create_task",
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
        if t == "create_task" && str_of(a, "title").is_none() {
            return Err(Error::Invalid("create_task necesita 'title'".into()));
        }
    }
    if TIME_EVENTS.contains(&event) {
        crate::advanced::parse_hhmm(str_of(trigger, "at").unwrap_or("09:00"))?;
    }
    match event {
        "due_date_arrives" => {
            let days = trigger.get("days_before").map(|v| v.as_i64().ok_or_else(|| Error::Invalid("days_before debe ser un número".into()))).transpose()?;
            if days.is_some_and(|d| !(-365..=365).contains(&d)) {
                return Err(Error::Invalid("days_before: entre -365 y 365".into()));
            }
        }
        "schedule" => {
            match str_of(trigger, "every").unwrap_or("") {
                "day" => {}
                "week" => {
                    let days: Vec<i64> = trigger.get("weekdays").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64).collect();
                    if days.is_empty() || days.iter().any(|d| !(1..=7).contains(d)) {
                        return Err(Error::Invalid("weekdays: días de la semana del 1 (lunes) al 7 (domingo)".into()));
                    }
                }
                "month" => {
                    let d = trigger.get("day_of_month").and_then(Value::as_i64).unwrap_or(0);
                    if !(1..=31).contains(&d) {
                        return Err(Error::Invalid("day_of_month: entre 1 y 31".into()));
                    }
                }
                "once" => {
                    chrono::NaiveDate::parse_from_str(str_of(trigger, "date").unwrap_or(""), "%Y-%m-%d")
                        .map_err(|_| Error::Invalid("date: AAAA-MM-DD".into()))?;
                }
                other => return Err(Error::Invalid(format!("every desconocido '{other}' (day, week, month u once)"))),
            }
            // Sin condiciones, una acción sobre tareas cambiaría todas las del espacio.
            let on_tasks = list.iter().any(|a| str_of(a, "type") != Some("create_task"));
            if on_tasks && conditions.as_array().is_none_or(|c| c.is_empty()) {
                return Err(Error::Invalid(
                    "una automatización programada que cambia tareas necesita al menos una condición (o usa solo create_task)".into(),
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

/// ¿Toca hoy una programada?
fn scheduled_today(trigger: &Value, today: chrono::NaiveDate) -> bool {
    use chrono::Datelike;
    match str_of(trigger, "every").unwrap_or("") {
        "day" => true,
        "week" => {
            let wd = today.weekday().number_from_monday() as i64;
            trigger.get("weekdays").and_then(Value::as_array).is_some_and(|d| d.iter().any(|x| x.as_i64() == Some(wd)))
        }
        "month" => {
            let want = trigger.get("day_of_month").and_then(Value::as_i64).unwrap_or(1) as u32;
            // 31 en un mes de 30 días: el último.
            let last = (28..=31).rev().find(|d| chrono::NaiveDate::from_ymd_opt(today.year(), today.month(), *d).is_some()).unwrap_or(28);
            today.day() == want.min(last)
        }
        "once" => str_of(trigger, "date") == Some(today.format("%Y-%m-%d").to_string().as_str()),
        _ => false,
    }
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
            "INSERT INTO automations (space_id, list_id, name, enabled, trigger, conditions, actions, created_by)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(space_id)
        .bind(new.list_id)
        .bind(name)
        .bind(new.enabled)
        .bind(new.trigger.to_string())
        .bind(conditions.to_string())
        .bind(new.actions.to_string())
        .bind(a.user_id)
        .fetch_one(&self.pool)
        .await?;
        self.skip_past_slot(id, &new.trigger).await?;
        self.require_automation(a, id).await
    }

    pub async fn update_automation(&self, a: &Actor, id: i64, patch: AutomationPatch) -> Result<Automation> {
        let cur = self.require_automation(a, id).await?;
        let name = match patch.name {
            Some(n) => required_name(&n)?,
            None => cur.name,
        };
        let trigger = patch.trigger.unwrap_or_else(|| cur.trigger.clone());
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
        if trigger != cur.trigger {
            sqlx::query("DELETE FROM automation_runs WHERE automation_id = ?").bind(id).execute(&self.pool).await?;
            self.skip_past_slot(id, &trigger).await?;
        }
        self.require_automation(a, id).await
    }

    /// Una programada creada (o cambiada) después de su hora de hoy empieza en la siguiente.
    async fn skip_past_slot(&self, id: i64, trigger: &Value) -> Result<()> {
        if str_of(trigger, "event") != Some("schedule") {
            return Ok(());
        }
        let today = crate::today();
        let now = chrono::Local::now().format("%H:%M").to_string();
        if scheduled_today(trigger, today) && now.as_str() >= str_of(trigger, "at").unwrap_or("09:00") {
            self.claim_run(id, &format!("day:{today}")).await?;
        }
        Ok(())
    }

    /// Anota una ejecución; `false` si ya estaba (no se repite).
    async fn claim_run(&self, id: i64, key: &str) -> Result<bool> {
        Ok(sqlx::query("INSERT OR IGNORE INTO automation_runs (automation_id, key) VALUES (?, ?)")
            .bind(id)
            .bind(key)
            .execute(&self.pool)
            .await?
            .rows_affected()
            > 0)
    }

    /// Ejecuta las automatizaciones por fecha y hora que toquen (lo llama el servidor cada poco).
    /// Devuelve cuántas veces se aplicaron.
    pub async fn run_time_automations(&self) -> Result<usize> {
        let today = crate::today();
        let now = chrono::Local::now().format("%H:%M").to_string();
        let rows: Vec<(AutomationRow, Option<i64>)> = {
            let raw: Vec<AutomationRow> = sqlx::query_as(&format!("{SELECT} WHERE enabled = 1 ORDER BY id")).fetch_all(&self.pool).await?;
            let mut out = Vec::new();
            for r in raw {
                let by: Option<i64> = sqlx::query_scalar("SELECT created_by FROM automations WHERE id = ?").bind(r.id).fetch_one(&self.pool).await?;
                out.push((r, by));
            }
            out
        };
        let mut ran = 0;
        for (row, created_by) in rows {
            let rule = Automation::from(row);
            let event = str_of(&rule.trigger, "event").unwrap_or("");
            if !TIME_EVENTS.contains(&event) || now.as_str() < str_of(&rule.trigger, "at").unwrap_or("09:00") {
                continue;
            }
            // En nombre de quien la creó (o de quien administra el espacio).
            let owner: Option<i64> = sqlx::query_scalar(
                "SELECT user_id FROM effective_space_members WHERE space_id = ? AND (user_id = ? OR role = 'owner') ORDER BY user_id = ? DESC LIMIT 1",
            )
            .bind(rule.space_id)
            .bind(created_by)
            .bind(created_by)
            .fetch_optional(&self.pool)
            .await?;
            let Some(user) = owner else { continue };
            let actor = Actor::via(user, format!("{AUTOMATION_VIA}: {}", rule.name));
            let open_tasks = |due: Option<String>| {
                let mut q = String::from(
                    "SELECT t.id FROM tasks t JOIN lists l ON l.id = t.list_id JOIN statuses s ON s.id = t.status_id
                     WHERE l.space_id = ? AND (? IS NULL OR t.list_id = ?) AND s.is_done = 0",
                );
                if due.is_some() {
                    q.push_str(" AND t.due_date = ?");
                }
                q.push_str(" ORDER BY t.id LIMIT 500");
                (q, due)
            };
            let mut errors: Vec<String> = Vec::new();
            let mut count = 0;
            match event {
                "due_date_arrives" => {
                    let days = rule.trigger.get("days_before").and_then(Value::as_i64).unwrap_or(0);
                    let target = (today + Duration::days(days)).format("%Y-%m-%d").to_string();
                    let (q, due) = open_tasks(Some(target.clone()));
                    let ids: Vec<i64> = sqlx::query_scalar(&q).bind(rule.space_id).bind(rule.list_id).bind(rule.list_id).bind(due).fetch_all(&self.pool).await?;
                    for id in ids {
                        if !self.claim_run(rule.id, &format!("due:{id}:{target}")).await? {
                            continue;
                        }
                        let task = self.task_raw(id).await?;
                        if !self.conditions_match(&rule.conditions, &task, &actor).await? {
                            continue;
                        }
                        if let Err(e) = self.apply_actions(&actor, &task, &rule.actions).await {
                            errors.push(e.to_string());
                        }
                        count += 1;
                    }
                }
                _ => {
                    if !scheduled_today(&rule.trigger, today) || !self.claim_run(rule.id, &format!("day:{today}")).await? {
                        continue;
                    }
                    let all = rule.actions.as_array().cloned().unwrap_or_default();
                    let (creates, on_tasks): (Vec<Value>, Vec<Value>) = all.into_iter().partition(|a| str_of(a, "type") == Some("create_task"));
                    for c in &creates {
                        if let Err(e) = self.action_create_task(&actor, c, rule.list_id, rule.space_id).await {
                            errors.push(e.to_string());
                        }
                    }
                    count += usize::from(!creates.is_empty());
                    if !on_tasks.is_empty() {
                        let (q, _) = open_tasks(None);
                        let ids: Vec<i64> = sqlx::query_scalar(&q).bind(rule.space_id).bind(rule.list_id).bind(rule.list_id).fetch_all(&self.pool).await?;
                        let actions = Value::Array(on_tasks);
                        for id in ids {
                            let task = self.task_raw(id).await?;
                            if self.conditions_match(&rule.conditions, &task, &actor).await? {
                                if let Err(e) = self.apply_actions(&actor, &task, &actions).await {
                                    errors.push(e.to_string());
                                }
                                count += 1;
                            }
                        }
                    }
                }
            }
            if count > 0 || !errors.is_empty() {
                sqlx::query(
                    "UPDATE automations SET run_count = run_count + ?, last_run_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), last_error = ? WHERE id = ?",
                )
                .bind(count as i64)
                .bind(errors.first())
                .bind(rule.id)
                .execute(&self.pool)
                .await?;
            }
            ran += count;
        }
        sqlx::query("DELETE FROM automation_runs WHERE at < strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-400 days')").execute(&self.pool).await?;
        Ok(ran)
    }

    /// Acción `create_task`: título (admite {fecha}), lista (la de la regla o la primera del
    /// espacio), vencimiento en N días, prioridad y responsable.
    async fn action_create_task(&self, actor: &Actor, action: &Value, list_id: Option<i64>, space_id: i64) -> Result<Task> {
        let title = str_of(action, "title").ok_or_else(|| Error::Invalid("create_task necesita 'title'".into()))?;
        let title = title.replace("{fecha}", &crate::today().format("%d/%m/%Y").to_string());
        let list_id = match action.get("list_id").and_then(Value::as_i64).or(list_id) {
            Some(l) => l,
            None => sqlx::query_scalar("SELECT id FROM lists WHERE space_id = ? ORDER BY folder_id IS NOT NULL, position, id LIMIT 1")
                .bind(space_id)
                .fetch_optional(&self.pool)
                .await?
                .ok_or_else(|| Error::Invalid("el espacio no tiene listas".into()))?,
        };
        let due_date = action
            .get("due_in_days")
            .and_then(Value::as_i64)
            .map(|d| (crate::today() + Duration::days(d.clamp(-3650, 3650))).format("%Y-%m-%d").to_string());
        let assignees = match str_of(action, "assignee") {
            None => None,
            Some("me") => Some(vec![actor.user_id]),
            Some(u) => Some(vec![self.find_user(u).await?.map(|u| u.id).ok_or_else(|| Error::Invalid(format!("no existe el usuario '{u}'")))?]),
        };
        self.create_task(
            actor,
            NewTask {
                list_id: Some(list_id),
                title,
                description: str_of(action, "description").map(str::to_string),
                priority: action.get("priority").and_then(parse_priority),
                due_date,
                assignees,
                ..Default::default()
            },
        )
        .await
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
                "create_task" => {
                    self.action_create_task(actor, action, Some(task.list_id), task.space_id).await?;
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
    async fn por_fecha_y_hora() {
        let (db, a) = setup().await;
        let day = |d: i64| (crate::today() + Duration::days(d)).format("%Y-%m-%d").to_string();
        let manana = db.create_task(&a, NewTask { list_id: Some(1), title: "Mañana".into(), due_date: Some(day(1)), ..Default::default() }).await.unwrap();
        let hoy = db.create_task(&a, NewTask { list_id: Some(1), title: "Hoy".into(), due_date: Some(day(0)), ..Default::default() }).await.unwrap();
        // Un día antes de la fecha límite: etiqueta y prioridad alta
        db.create_automation(
            &a,
            1,
            rule(
                "Aviso",
                json!({ "event": "due_date_arrives", "days_before": 1, "at": "00:00" }),
                json!([]),
                json!([{ "type": "add_tag", "tag": "vence-mañana" }, { "type": "set_priority", "priority": "high" }]),
            ),
        )
        .await
        .unwrap();
        assert_eq!(db.run_time_automations().await.unwrap(), 1);
        let t = db.get_task(&a, manana.id).await.unwrap();
        assert_eq!((t.tags.clone(), t.priority), (vec!["vence-mañana".to_string()], 2));
        assert!(db.get_task(&a, hoy.id).await.unwrap().tags.is_empty());
        assert_eq!(t.updated_via.as_deref(), Some("Automatización: Aviso"));
        // No se repite
        assert_eq!(db.run_time_automations().await.unwrap(), 0);

        // Cada día: crear una tarea (creada después de su hora: empieza mañana)
        let diaria = db
            .create_automation(&a, 1, rule("Diario", json!({ "event": "schedule", "every": "day", "at": "00:00" }), json!([]), json!([{ "type": "create_task", "title": "Diario {fecha}", "due_in_days": 0 }])))
            .await
            .unwrap();
        assert_eq!(db.run_time_automations().await.unwrap(), 0, "hoy ya pasó su hora");
        sqlx::query("DELETE FROM automation_runs WHERE automation_id = ?").bind(diaria.id).execute(&db.pool).await.unwrap();
        assert_eq!(db.run_time_automations().await.unwrap(), 1);
        assert_eq!(db.run_time_automations().await.unwrap(), 0, "una vez al día");
        let creadas = db.list_tasks(&a, TaskFilter { q: Some("Diario".into()), ..Default::default() }).await.unwrap();
        assert_eq!(creadas.len(), 1);
        assert!(creadas[0].title.starts_with("Diario ") && creadas[0].due_date.as_deref() == Some(day(0).as_str()), "{:?}", creadas[0].title);

        // Validaciones
        let bad = |t: Value, c: Value, x: Value| rule("x", t, c, x);
        for (t, c, x) in [
            (json!({ "event": "schedule", "every": "week", "weekdays": [] }), json!([]), json!([{ "type": "create_task", "title": "x" }])),
            (json!({ "event": "schedule", "every": "day", "at": "25:00" }), json!([]), json!([{ "type": "create_task", "title": "x" }])),
            (json!({ "event": "schedule", "every": "day" }), json!([]), json!([{ "type": "set_priority", "priority": 1 }])),
            (json!({ "event": "due_date_arrives", "days_before": 999 }), json!([]), json!([{ "type": "add_tag", "tag": "x" }])),
            (json!({ "event": "task_created" }), json!([]), json!([{ "type": "create_task" }])),
        ] {
            assert!(db.create_automation(&a, 1, bad(t.clone(), c, x)).await.is_err(), "{t}");
        }
        // Programada sobre tareas, con condición: las vencidas pasan a urgentes
        let vieja = db.create_task(&a, NewTask { list_id: Some(1), title: "Vencida".into(), due_date: Some(day(-3)), ..Default::default() }).await.unwrap();
        let r = db
            .create_automation(&a, 1, rule("Vencidas", json!({ "event": "schedule", "every": "week", "weekdays": [1, 2, 3, 4, 5, 6, 7], "at": "00:00" }), json!([{ "field": "tag", "op": "is_not", "value": "x" }, { "field": "due", "op": "not_empty" }]), json!([{ "type": "add_tag", "tag": "revisar" }])))
            .await
            .unwrap();
        sqlx::query("DELETE FROM automation_runs WHERE automation_id = ?").bind(r.id).execute(&db.pool).await.unwrap();
        db.run_time_automations().await.unwrap();
        assert!(db.get_task(&a, vieja.id).await.unwrap().tags.contains(&"revisar".to_string()));
    }

    #[tokio::test]
    async fn recordatorios_relativos() {
        let (db, a) = setup().await;
        let t = db.create_task(&a, NewTask { list_id: Some(1), title: "Entregar".into(), due_date: Some("2030-01-10".into()), ..Default::default() }).await.unwrap();
        let r = db.add_reminder(&a, t.id, NewReminder { before_days: Some(1), at_time: Some("8:30".into()), ..Default::default() }).await.unwrap();
        let local = |iso: &str| chrono::DateTime::parse_from_rfc3339(iso).unwrap().with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string();
        assert_eq!(local(&r.remind_at), "2030-01-09 08:30");
        assert_eq!((r.before_days, r.at_time.as_deref()), (Some(1), Some("08:30")));
        // Cambia la fecha límite: el recordatorio la sigue
        db.update_task(&a, t.id, TaskPatch { due_date: Some(Some("2030-02-01".into())), ..Default::default() }).await.unwrap();
        let after = &db.task_detail(&a, t.id).await.unwrap().reminders[0];
        assert_eq!(local(&after.remind_at), "2030-01-31 08:30");
        // Sin fecha límite no tiene sentido: se quita
        db.update_task(&a, t.id, TaskPatch { due_date: Some(None), ..Default::default() }).await.unwrap();
        assert!(db.task_detail(&a, t.id).await.unwrap().reminders.is_empty());
        assert!(db.add_reminder(&a, t.id, NewReminder { before_days: Some(0), ..Default::default() }).await.is_err(), "sin fecha límite");

        // En una tarea que se repite con copia, la siguiente lleva el suyo
        let rep = db
            .create_task(&a, NewTask { list_id: Some(1), title: "Pagar".into(), due_date: Some("2030-03-05".into()), recurrence: Some(Recurrence { freq: Freq::Monthly, interval: 1, mode: RecurMode::Copy }), ..Default::default() })
            .await
            .unwrap();
        db.add_reminder(&a, rep.id, NewReminder { before_days: Some(2), ..Default::default() }).await.unwrap();
        db.complete_task(&a, rep.id).await.unwrap();
        let next = db.list_tasks(&a, TaskFilter { q: Some("Pagar".into()), ..Default::default() }).await.unwrap()[0].id;
        let rem = &db.task_detail(&a, next).await.unwrap().reminders[0];
        assert_eq!(local(&rem.remind_at), "2030-04-03 09:00");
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
