//! Importar tareas desde un CSV: una hoja de cálculo, un export de Orbita o de ClickUp, Trello,
//! Asana… Las columnas se reconocen por su nombre (en español o en inglés); las que coinciden con
//! un campo personalizado del espacio se rellenan; el resto se ignoran y se avisa.

use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, NaiveDate, TimeZone};
use serde::Serialize;
use serde_json::{json, Value};

use crate::automations::parse_priority;
use crate::models::*;
use crate::transfer::parse_csv;
use crate::{Db, Error, Result};

const MAX_ROWS: usize = 20_000;

/// Qué es cada columna.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CsvRole {
    Title,
    Description,
    Status,
    Done,
    Priority,
    Due,
    Start,
    Tags,
    Assignees,
    List,
    Folder,
    Points,
    Sprint,
    Id,
    Parent,
    Created,
    Completed,
    Field,
    Ignored,
}

#[derive(Debug, Clone, Serialize)]
pub struct CsvColumn {
    pub name: String,
    pub role: CsvRole,
    /// Campo personalizado, si `role` es `field`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CsvReport {
    pub columns: Vec<CsvColumn>,
    pub rows: usize,
    /// Tareas creadas (0 en la vista previa).
    pub created: usize,
    pub lists_created: Vec<String>,
    pub statuses_created: Vec<String>,
    pub warnings: Vec<String>,
    /// Filas que no se pudieron importar (las primeras).
    pub errors: Vec<String>,
    /// Las primeras tareas tal como se van a crear.
    pub sample: Vec<Value>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct CsvOptions {
    pub space_id: i64,
    /// Todas las tareas a esta lista; sin ella, se usa la columna «Lista» (y se crean las que falten).
    #[serde(default)]
    pub list_id: Option<i64>,
}

/// Nombre de columna normalizado: minúsculas, sin tildes, espacios simples.
fn norm(s: &str) -> String {
    let lower: String = s
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' => 'a',
            'é' | 'è' | 'ë' => 'e',
            'í' | 'ì' | 'ï' => 'i',
            'ó' | 'ò' | 'ö' => 'o',
            'ú' | 'ù' | 'ü' => 'u',
            '_' | '-' => ' ',
            c => c,
        })
        .collect();
    lower.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn role_of(header: &str) -> CsvRole {
    use CsvRole::*;
    match norm(header).as_str() {
        "titulo" | "title" | "nombre" | "name" | "task name" | "tarea" | "card name" | "summary" | "asunto" | "task" => Title,
        "descripcion" | "description" | "task content" | "notes" | "notas" | "card description" | "content" | "contenido" | "detalles" => Description,
        "estado" | "status" | "section/column" | "seccion" | "columna" | "column" => Status,
        "terminada" | "done" | "completed" | "hecha" | "is done" => Done,
        "prioridad" | "priority" => Priority,
        "vencimiento" | "fecha limite" | "due date" | "due" | "fecha de vencimiento" | "deadline" | "vence" => Due,
        "inicio" | "start date" | "start" | "fecha de inicio" | "empieza" => Start,
        "etiquetas" | "tags" | "labels" | "etiqueta" | "tag" => Tags,
        "responsables" | "responsable" | "assignee" | "assignees" | "asignado" | "asignados" | "assigned to" | "members" => Assignees,
        "lista" | "list" | "list name" | "nombre de lista" => List,
        "carpeta" | "folder" | "folder name" => Folder,
        "puntos" | "points" | "story points" | "sprint points" => Points,
        "sprint" => Sprint,
        "id" | "task id" | "external id" | "card id" => Id,
        "tarea padre" | "parent" | "parent task" | "parent id" | "parent task id" => Parent,
        "creada" | "date created" | "created at" | "created" | "fecha de creacion" => Created,
        "completada" | "date done" | "date closed" | "completed at" | "fecha de finalizacion" => Completed,
        _ => Ignored,
    }
}

/// Fecha flexible → AAAA-MM-DD. Admite ISO, D/M/AAAA (o M/D/AAAA si es inequívoco o lleva
/// AM/PM, como en inglés de EE. UU.), marcas de tiempo en ms o s y «December 11, 2026».
pub fn parse_flexible_date(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let fmt = |d: NaiveDate| d.format("%Y-%m-%d").to_string();
    let local = |secs: i64| chrono::Local.timestamp_opt(secs, 0).single().map(|t| fmt(t.date_naive()));
    if s.chars().all(|c| c.is_ascii_digit()) {
        return match s.len() {
            13 => local(s.parse::<i64>().ok()? / 1000),
            10 => local(s.parse().ok()?),
            _ => None,
        };
    }
    if let Ok(t) = chrono::DateTime::parse_from_rfc3339(s) {
        return Some(fmt(t.with_timezone(&chrono::Local).date_naive()));
    }
    // Solo la parte de la fecha («2026-12-11 09:00», «11/12/2026, 9:00 AM»)
    let us = s.to_lowercase().contains(" am") || s.to_lowercase().contains(" pm");
    let head = s.split([' ', ',', 'T']).find(|p| !p.is_empty()).unwrap_or(s);
    for f in ["%Y-%m-%d", "%Y/%m/%d"] {
        if let Ok(d) = NaiveDate::parse_from_str(head, f) {
            return Some(fmt(d));
        }
    }
    let parts: Vec<&str> = head.split(['/', '-', '.']).collect();
    if parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
        let (a, b, mut y): (u32, u32, i32) = (parts[0].parse().ok()?, parts[1].parse().ok()?, parts[2].parse().ok()?);
        if y < 100 {
            y += 2000;
        }
        let (d, m) = if a > 12 {
            (a, b)
        } else if b > 12 || us {
            (b, a)
        } else {
            (a, b)
        };
        return NaiveDate::from_ymd_opt(y, m, d).map(fmt);
    }
    // Nombres de mes: «December 11, 2026», «11 de diciembre de 2026», «Thu, Dec 11th 2026»
    const MONTHS: [(&str, u32); 24] = [
        ("jan", 1), ("feb", 2), ("mar", 3), ("apr", 4), ("may", 5), ("jun", 6), ("jul", 7), ("aug", 8), ("sep", 9), ("oct", 10), ("nov", 11), ("dec", 12),
        ("ene", 1), ("abr", 4), ("ago", 8), ("dic", 12), ("enero", 1), ("febrero", 2), ("marzo", 3), ("abril", 4), ("mayo", 5), ("junio", 6), ("julio", 7), ("agosto", 8),
    ];
    let lower = s.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let mut month = None;
    for w in &words {
        if let Some((_, m)) = MONTHS.iter().find(|(name, _)| w.starts_with(name) && w.chars().all(char::is_alphabetic)) {
            month = Some(*m);
            break;
        }
        // septiembre, octubre, noviembre, diciembre empiezan como sep/oct/nov/dic
    }
    let month = month?;
    let mut day = None;
    let mut year = None;
    for w in &words {
        let digits: String = w.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            continue;
        }
        let n: i32 = digits.parse().ok()?;
        if digits.len() == 4 {
            year = Some(n);
        } else if day.is_none() && (1..=31).contains(&n) {
            day = Some(n as u32);
        }
    }
    NaiveDate::from_ymd_opt(year.unwrap_or_else(|| crate::today().year()), month, day?).map(fmt)
}

fn split_multi(s: &str) -> Vec<String> {
    s.split([',', ';', '|']).map(str::trim).filter(|x| !x.is_empty()).map(str::to_string).collect()
}

fn is_yes(s: &str) -> bool {
    matches!(norm(s).as_str(), "si" | "yes" | "true" | "1" | "x" | "hecha" | "done" | "completed" | "completada" | "terminada")
}

const DONE_WORDS: [&str; 9] = ["hecho", "hecha", "terminada", "completada", "done", "complete", "completed", "closed", "cerrada"];

/// Una fila ya interpretada.
#[derive(Debug, Default)]
struct Row {
    line: usize,
    title: String,
    description: Option<String>,
    status: Option<String>,
    done: bool,
    priority: Option<i64>,
    due: Option<String>,
    start: Option<String>,
    tags: Vec<String>,
    assignees: Vec<i64>,
    list: Option<String>,
    folder: Option<String>,
    points: Option<f64>,
    sprint: Option<i64>,
    id: Option<String>,
    parent: Option<String>,
    created: Option<String>,
    completed: Option<String>,
    fields: BTreeMap<String, Value>,
}

impl Db {
    /// Importa (o con `dry_run`, analiza) un CSV de tareas.
    pub async fn import_csv(&self, a: &Actor, text: &str, opts: CsvOptions, dry_run: bool) -> Result<CsvReport> {
        self.require_space(a, opts.space_id).await?;
        let tree = self.tree(a).await?;
        let space = tree
            .into_iter()
            .find(|s| s.space.id == opts.space_id)
            .ok_or_else(|| Error::NotFound(format!("espacio {}", opts.space_id)))?;
        if let Some(l) = opts.list_id {
            if !space.lists.iter().any(|x| x.list.id == l) {
                return Err(Error::Invalid("la lista no es de ese espacio".into()));
            }
        }
        let mut table = parse_csv(text);
        if table.len() < 2 {
            return Err(Error::Invalid("el CSV no tiene filas (la primera debe ser la cabecera)".into()));
        }
        let header = table.remove(0);
        if table.len() > MAX_ROWS {
            return Err(Error::Invalid(format!("demasiadas filas ({}; máx. {MAX_ROWS})", table.len())));
        }

        let mut report = CsvReport { dry_run, rows: table.len(), ..Default::default() };
        let mut columns: Vec<CsvColumn> = Vec::new();
        for h in &header {
            let mut role = role_of(h);
            let mut field = None;
            if let Some(f) = space.fields.iter().find(|f| norm(&f.name) == norm(h)) {
                if role == CsvRole::Ignored {
                    role = CsvRole::Field;
                    field = Some(f.name.clone());
                }
            }
            // Una sola columna por papel (la primera).
            if role != CsvRole::Field && role != CsvRole::Ignored && columns.iter().any(|c| c.role == role) {
                role = CsvRole::Ignored;
            }
            columns.push(CsvColumn { name: h.trim().to_string(), role, field });
        }
        if !columns.iter().any(|c| c.role == CsvRole::Title) {
            return Err(Error::Invalid(format!(
                "no encuentro la columna del título. Cabeceras: {}",
                header.join(", ")
            )));
        }
        if opts.list_id.is_none() && !columns.iter().any(|c| c.role == CsvRole::List) {
            return Err(Error::Invalid("elige una lista: el CSV no tiene columna «Lista»".into()));
        }
        let ignored: Vec<&str> = columns
            .iter()
            .filter(|c| c.role == CsvRole::Ignored && !matches!(norm(&c.name).as_str(), "espacio" | "space" | "space name" | "actualizada" | "date updated" | "updated at"))
            .map(|c| c.name.as_str())
            .collect();
        if !ignored.is_empty() {
            report.warnings.push(format!("Columnas que no se importan: {}.", ignored.join(", ")));
        }
        report.columns = columns.clone();

        // ---- Interpretar las filas ----
        let sprints = self.list_sprints(a, opts.space_id).await?;
        let mut bad_dates = 0;
        let mut unknown_people: Vec<String> = Vec::new();
        let mut unknown_sprints: Vec<String> = Vec::new();
        let mut bad_priority = 0;
        let mut rows: Vec<Row> = Vec::new();
        for (i, cells) in table.iter().enumerate() {
            let mut r = Row { line: i + 2, ..Default::default() };
            for (c, col) in columns.iter().enumerate() {
                let v = cells.get(c).map(|s| s.trim()).unwrap_or("");
                if v.is_empty() {
                    continue;
                }
                let mut date = |v: &str| {
                    let d = parse_flexible_date(v);
                    if d.is_none() {
                        bad_dates += 1;
                    }
                    d
                };
                match col.role {
                    CsvRole::Title => r.title = v.to_string(),
                    CsvRole::Description => r.description = Some(v.to_string()),
                    CsvRole::Status => r.status = Some(v.to_string()),
                    CsvRole::Done => r.done = is_yes(v),
                    CsvRole::Priority => match parse_priority(&json!(v)).or_else(|| (norm(v) == "sin prioridad").then_some(0)) {
                        Some(p) => r.priority = Some(p),
                        None => bad_priority += 1,
                    },
                    CsvRole::Due => r.due = date(v),
                    CsvRole::Start => r.start = date(v),
                    CsvRole::Tags => r.tags = split_multi(v),
                    CsvRole::Assignees => {
                        for who in split_multi(v) {
                            let w = norm(&who);
                            match space.members.iter().find(|m| norm(&m.username) == w || norm(&m.name) == w) {
                                Some(m) if !r.assignees.contains(&m.id) => r.assignees.push(m.id),
                                Some(_) => {}
                                None => {
                                    if !unknown_people.contains(&who) {
                                        unknown_people.push(who);
                                    }
                                }
                            }
                        }
                    }
                    CsvRole::List => r.list = Some(v.to_string()),
                    CsvRole::Folder => r.folder = Some(v.to_string()),
                    CsvRole::Points => r.points = v.replace(',', ".").parse().ok(),
                    CsvRole::Sprint => match sprints.iter().find(|s| norm(&s.name) == norm(v)) {
                        Some(s) => r.sprint = Some(s.id),
                        None => {
                            if !unknown_sprints.contains(&v.to_string()) {
                                unknown_sprints.push(v.to_string());
                            }
                        }
                    },
                    CsvRole::Id => r.id = Some(v.to_string()),
                    CsvRole::Parent => r.parent = Some(v.trim_start_matches('#').to_string()),
                    CsvRole::Created => r.created = parse_flexible_date(v),
                    CsvRole::Completed => {
                        r.completed = parse_flexible_date(v);
                        r.done = true;
                    }
                    CsvRole::Field => {
                        let f = space.fields.iter().find(|f| Some(&f.name) == col.field.as_ref()).expect("campo");
                        let value = match f.kind {
                            FieldKind::Number => v.replace(',', ".").parse::<f64>().ok().map(|n| json!(n)),
                            FieldKind::Checkbox => Some(json!(is_yes(v))),
                            FieldKind::Date => parse_flexible_date(v).map(|d| json!(d)),
                            FieldKind::Relation => None,
                            _ => Some(json!(v)),
                        };
                        if let Some(value) = value {
                            r.fields.insert(f.name.clone(), value);
                        }
                    }
                    CsvRole::Ignored => {}
                }
            }
            if r.title.is_empty() {
                report.errors.push(format!("Fila {}: sin título, se omite.", r.line));
                continue;
            }
            rows.push(r);
        }
        if bad_dates > 0 {
            report.warnings.push(format!("{bad_dates} fechas no se entendieron y se dejan vacías."));
        }
        if bad_priority > 0 {
            report.warnings.push(format!("{bad_priority} prioridades no se entendieron (urgente, alta, normal, baja)."));
        }
        if !unknown_people.is_empty() {
            report.warnings.push(format!("Responsables que no son miembros del espacio (se omiten): {}.", unknown_people.join(", ")));
        }
        if !unknown_sprints.is_empty() {
            report.warnings.push(format!("Sprints que no existen en el espacio (se omiten): {}.", unknown_sprints.join(", ")));
        }

        // ---- Listas y estados ----
        let find_list = |name: &str| space.lists.iter().find(|l| norm(&l.list.name) == norm(name)).map(|l| l.list.id);
        let mut new_lists: Vec<(String, Option<String>)> = Vec::new();
        if opts.list_id.is_none() {
            for r in &rows {
                let name = r.list.clone().unwrap_or_else(|| "Importadas".into());
                if find_list(&name).is_none() && !new_lists.iter().any(|(n, _)| norm(n) == norm(&name)) {
                    new_lists.push((name, r.folder.clone()));
                }
            }
        }
        report.lists_created = new_lists.iter().map(|(n, _)| n.clone()).collect();

        // Estados de cada lista (existentes o por crear), por nombre normalizado.
        let mut list_statuses: HashMap<String, Vec<(String, bool)>> = HashMap::new();
        for l in &space.lists {
            list_statuses.insert(norm(&l.list.name), l.statuses.iter().map(|s| (s.name.clone(), s.is_done)).collect());
        }
        let default_statuses: Vec<(String, bool)> = vec![("Por hacer".into(), false), ("En progreso".into(), false), ("Hecho".into(), true)];
        let list_key = |r: &Row| -> String {
            match opts.list_id {
                Some(id) => norm(&space.lists.iter().find(|l| l.list.id == id).expect("lista").list.name),
                None => norm(r.list.as_deref().unwrap_or("Importadas")),
            }
        };
        let mut statuses_to_create: Vec<(String, String)> = Vec::new(); // (lista, estado)
        for r in &rows {
            let Some(st) = &r.status else { continue };
            let key = list_key(r);
            let known = list_statuses.get(&key).cloned().unwrap_or_else(|| default_statuses.clone());
            let exists = known.iter().any(|(n, _)| norm(n) == norm(st));
            let done_word = DONE_WORDS.contains(&norm(st).as_str());
            if !exists && !done_word && !statuses_to_create.iter().any(|(l, s)| *l == key && norm(s) == norm(st)) {
                statuses_to_create.push((key, st.clone()));
            }
        }
        report.statuses_created = statuses_to_create.iter().map(|(_, s)| s.clone()).collect();
        report.statuses_created.dedup();

        report.sample = rows
            .iter()
            .take(5)
            .map(|r| {
                json!({
                    "title": r.title, "list": r.list, "status": r.status, "done": r.done,
                    "priority": r.priority, "due_date": r.due, "tags": r.tags, "parent": r.parent,
                })
            })
            .collect();

        if dry_run {
            return Ok(report);
        }

        // ---- Crear ----
        let imp = a.importing("CSV");
        let mut list_ids: HashMap<String, i64> = space.lists.iter().map(|l| (norm(&l.list.name), l.list.id)).collect();
        let mut folder_ids: HashMap<String, i64> = space.folders.iter().map(|f| (norm(&f.name), f.id)).collect();
        for (name, folder) in &new_lists {
            let folder_id = match folder {
                Some(f) => match folder_ids.get(&norm(f)) {
                    Some(id) => Some(*id),
                    None => {
                        let created = self.create_folder(a, NewFolder { space_id: opts.space_id, name: f.clone() }).await?;
                        folder_ids.insert(norm(f), created.id);
                        Some(created.id)
                    }
                },
                None => None,
            };
            let l = self.create_list(a, NewList { space_id: opts.space_id, name: name.clone(), folder_id }).await?;
            list_ids.insert(norm(name), l.list.id);
        }
        for (list_key, status) in &statuses_to_create {
            let list_id = list_ids[list_key];
            self.create_status(a, list_id, NewStatus { name: status.clone(), color: None, is_done: Some(false) }).await?;
        }

        // Padres antes que hijos: las filas sin padre primero.
        let (top, children): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| r.parent.is_none());
        let mut created_by_key: HashMap<String, i64> = HashMap::new();
        let mut missing_parent = 0;
        for r in top.into_iter().chain(children) {
            let list_id = match opts.list_id {
                Some(id) => id,
                None => list_ids[&norm(r.list.as_deref().unwrap_or("Importadas"))],
            };
            let statuses = self.statuses(a, list_id).await?;
            let status_id = match (&r.status, r.done) {
                (_, true) => statuses.iter().find(|s| s.is_done).map(|s| s.id),
                (Some(st), false) => statuses
                    .iter()
                    .find(|s| norm(&s.name) == norm(st))
                    .or_else(|| DONE_WORDS.contains(&norm(st).as_str()).then(|| statuses.iter().find(|s| s.is_done)).flatten())
                    .map(|s| s.id),
                (None, false) => None,
            };
            let parent_id = match &r.parent {
                Some(p) => {
                    let found = created_by_key.get(&format!("id:{p}")).or_else(|| created_by_key.get(&format!("title:{}", norm(p)))).copied();
                    if found.is_none() {
                        missing_parent += 1;
                    }
                    found
                }
                None => None,
            };
            let mut new = NewTask {
                list_id: if parent_id.is_some() { None } else { Some(list_id) },
                parent_id,
                title: r.title.clone(),
                description: r.description.clone(),
                status_id,
                priority: r.priority,
                start_date: r.start.clone().filter(|s| r.due.as_ref().is_none_or(|d| s <= d)),
                due_date: r.due.clone(),
                tags: (!r.tags.is_empty()).then(|| r.tags.clone()),
                sprint_id: r.sprint,
                points: r.points.filter(|p| *p >= 0.0),
                assignees: (!r.assignees.is_empty()).then(|| r.assignees.clone()),
                fields: (!r.fields.is_empty()).then(|| r.fields.clone()),
                ..Default::default()
            };
            let task = match self.create_task(&imp, new.clone()).await {
                Ok(t) => t,
                // Si fallan los campos personalizados, se crea sin ellos.
                Err(Error::Invalid(e)) if new.fields.is_some() => {
                    new.fields = None;
                    match self.create_task(&imp, new).await {
                        Ok(t) => {
                            report.errors.push(format!("Fila {}: campos personalizados no válidos ({e}); se importa sin ellos.", r.line));
                            t
                        }
                        Err(e) => {
                            report.errors.push(format!("Fila {}: {e}", r.line));
                            continue;
                        }
                    }
                }
                Err(e) => {
                    report.errors.push(format!("Fila {}: {e}", r.line));
                    continue;
                }
            };
            // Fechas originales de creación y de finalización.
            if r.created.is_some() || (r.completed.is_some() && task.is_done) {
                sqlx::query("UPDATE tasks SET created_at = COALESCE(?, created_at), completed_at = CASE WHEN completed_at IS NULL THEN NULL ELSE COALESCE(?, completed_at) END WHERE id = ?")
                    .bind(r.created.as_ref().map(|d| format!("{d}T12:00:00.000Z")))
                    .bind(r.completed.as_ref().map(|d| format!("{d}T12:00:00.000Z")))
                    .bind(task.id)
                    .execute(&self.pool)
                    .await?;
            }
            if let Some(id) = &r.id {
                created_by_key.insert(format!("id:{id}"), task.id);
            }
            created_by_key.entry(format!("title:{}", norm(&r.title))).or_insert(task.id);
            report.created += 1;
        }
        if missing_parent > 0 {
            report.warnings.push(format!("{missing_parent} subtareas no encontraron su tarea padre y se crean sueltas."));
        }
        report.errors.truncate(50);
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fechas_flexibles() {
        let p = |s: &str| parse_flexible_date(s);
        assert_eq!(p("2026-12-11").as_deref(), Some("2026-12-11"));
        assert_eq!(p("2026-12-11 09:30").as_deref(), Some("2026-12-11"));
        assert_eq!(p("11/12/2026").as_deref(), Some("2026-12-11"), "día/mes en español");
        assert_eq!(p("12/25/2026").as_deref(), Some("2026-12-25"), "mes/día inequívoco");
        assert_eq!(p("12/11/2026, 9:00:00 AM").as_deref(), Some("2026-12-11"), "con AM/PM: mes/día");
        assert_eq!(p("11.12.26").as_deref(), Some("2026-12-11"));
        assert_eq!(p("December 11, 2026").as_deref(), Some("2026-12-11"));
        assert_eq!(p("Thursday, Dec 11th 2026").as_deref(), Some("2026-12-11"));
        assert_eq!(p("11 de diciembre de 2026").as_deref(), Some("2026-12-11"));
        assert!(p("1797000000000").is_some(), "milisegundos");
        assert_eq!(p("pronto"), None);
        assert_eq!(p("31/02/2026"), None);
    }

    #[test]
    fn columnas() {
        assert_eq!(role_of("Task Name"), CsvRole::Title);
        assert_eq!(role_of(" Título "), CsvRole::Title);
        assert_eq!(role_of("Fecha límite"), CsvRole::Due);
        assert_eq!(role_of("Section/Column"), CsvRole::Status);
        assert_eq!(role_of("Due_Date"), CsvRole::Due);
        assert_eq!(role_of("Color favorito"), CsvRole::Ignored);
    }

    async fn setup() -> (Db, Actor) {
        let db = Db::open_in_memory().await.unwrap();
        let u = db.create_user(NewUser { username: "yo".into(), name: "Yo Mismo".into(), password: "contraseña-segura".into() }).await.unwrap();
        (db, Actor::user(u.id))
    }

    #[tokio::test]
    async fn importa_con_listas_estados_subtareas_y_campos() {
        let (db, a) = setup().await;
        db.create_field(&a, 1, NewField { name: "Horas".into(), kind: FieldKind::Number, options: vec![] }).await.unwrap();
        let csv = "Task ID,Task Name,Status,Priority,Due Date,Tags,Assignees,List Name,Folder Name,Parent ID,Horas,Color\n\
                   a1,Diseño,in review,high,12/20/2026,ux;web,yo,Web,Clientes,,3,rojo\n\
                   a2,Maqueta,Complete,,2026-12-21,,Yo Mismo,Web,Clientes,a1,\"2,5\",\n\
                   a3,Llamar,to do,urgente,pronto,,fulano,Ventas,,,,\n\
                   ,,,,,,,,,,,\n";
        let opts = CsvOptions { space_id: 1, list_id: None };
        let preview = db.import_csv(&a, csv, opts.clone(), true).await.unwrap();
        assert_eq!((preview.rows, preview.created), (3, 0));
        assert_eq!(preview.lists_created, ["Web", "Ventas"]);
        assert_eq!(preview.statuses_created, ["in review", "to do"]);
        assert!(preview.warnings.iter().any(|w| w.contains("Color")));
        assert!(preview.warnings.iter().any(|w| w.contains("fulano")));
        assert!(preview.warnings.iter().any(|w| w.contains("1 fechas")));
        assert!(db.tree(&a).await.unwrap()[0].lists.len() == 1, "la vista previa no crea nada");

        let r = db.import_csv(&a, csv, opts, false).await.unwrap();
        assert_eq!(r.created, 3, "{:?}", r.errors);
        let tree = db.tree(&a).await.unwrap();
        let web = tree[0].lists.iter().find(|l| l.list.name == "Web").unwrap();
        assert_eq!(tree[0].folders[0].name, "Clientes");
        assert_eq!(web.list.folder_id, Some(tree[0].folders[0].id));
        let tasks = db.list_tasks(&a, TaskFilter { space_id: Some(1), include_done: Some(true), ..Default::default() }).await.unwrap();
        let diseno = tasks.iter().find(|t| t.title == "Diseño").unwrap();
        let maqueta = tasks.iter().find(|t| t.title == "Maqueta").unwrap();
        assert_eq!((diseno.status_name.as_str(), diseno.priority, diseno.due_date.as_deref()), ("in review", 2, Some("2026-12-20")));
        assert_eq!(diseno.tags, ["ux", "web"]);
        assert_eq!(diseno.assignees[0].id, a.user_id);
        assert_eq!(maqueta.parent_id, Some(diseno.id));
        assert!(maqueta.is_done, "«Complete» es un estado terminado");
        let horas = tree[0].fields[0].id.to_string();
        assert_eq!(maqueta.fields[&horas], json!(2.5));
        // Sin notificaciones por importar
        assert!(db.inbox(&a, true, 50).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn reimporta_el_csv_de_orbita() {
        let (db, a) = setup().await;
        let t = db.create_task(&a, NewTask { list_id: Some(1), title: "Original".into(), priority: Some(1), tags: Some(vec!["x".into()]), ..Default::default() }).await.unwrap();
        db.create_task(&a, NewTask { parent_id: Some(t.id), title: "Hija".into(), ..Default::default() }).await.unwrap();
        db.complete_task(&a, t.id).await.unwrap();
        let csv = db.export_tasks_csv(&a, None).await.unwrap();
        let list = db.create_list(&a, NewList { space_id: 1, name: "Copia".into(), folder_id: None }).await.unwrap();
        let r = db.import_csv(&a, &csv, CsvOptions { space_id: 1, list_id: Some(list.list.id) }, false).await.unwrap();
        assert_eq!(r.created, 2, "{:?} {:?}", r.errors, r.warnings);
        let copia = db.list_tasks(&a, TaskFilter { list_id: Some(list.list.id), include_done: Some(true), ..Default::default() }).await.unwrap();
        let orig = copia.iter().find(|t| t.title == "Original").unwrap();
        assert!(orig.is_done && orig.priority == 1 && orig.tags == ["x"]);
        assert_eq!(copia.iter().find(|t| t.title == "Hija").unwrap().parent_id, Some(orig.id));
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    }

    #[tokio::test]
    async fn errores_claros() {
        let (db, a) = setup().await;
        let o = CsvOptions { space_id: 1, list_id: None };
        assert!(matches!(db.import_csv(&a, "solo cabecera", o.clone(), true).await, Err(Error::Invalid(_))));
        assert!(matches!(db.import_csv(&a, "Color,Talla\nrojo,M", o.clone(), true).await, Err(Error::Invalid(m)) if m.contains("título")));
        assert!(matches!(db.import_csv(&a, "Nombre\nUna", o, true).await, Err(Error::Invalid(m)) if m.contains("lista")));
    }
}
