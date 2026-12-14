//! Importar tareas desde un CSV: una hoja de cálculo, un export de Elyptia o de ClickUp, Trello,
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
    /// Tiempo registrado (total).
    TimeSpent,
    Comments,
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
    /// Personas sin acceso creadas (o que se crearían) para responsables, tiempo y comentarios.
    pub people_created: Vec<String>,
    /// Registros de tiempo y comentarios importados (o que se importarían).
    pub time_entries: usize,
    pub comments: usize,
    /// Tareas creadas por clave (`key` de `import_tasks`) → id en Elyptia, para enlazar otras.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub ids: BTreeMap<String, i64>,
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
        "time spent" | "time spent text" | "time tracked" | "tracked time" | "tiempo registrado" | "tiempo dedicado" => TimeSpent,
        "comments" | "comentarios" | "comment" | "comentario" => Comments,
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
    let s = s.trim();
    let s = s.strip_prefix('[').and_then(|x| x.strip_suffix(']')).unwrap_or(s);
    s.split([',', ';', '|']).map(str::trim).filter(|x| !x.is_empty()).map(str::to_string).collect()
}

fn is_yes(s: &str) -> bool {
    matches!(norm(s).as_str(), "si" | "yes" | "true" | "1" | "x" | "hecha" | "done" | "completed" | "completada" | "terminada")
}

const DONE_WORDS: [&str; 9] = ["hecho", "hecha", "terminada", "completada", "done", "complete", "completed", "closed", "cerrada"];

/// Tiempo registrado de una tarea importada.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct ImportTime {
    /// Quién (nombre o usuario); sin él, el primer responsable o quien importa.
    #[serde(default)]
    pub person: Option<String>,
    pub minutes: i64,
    /// Día (AAAA-MM-DD u otro formato reconocible); sin él, el de finalización o creación.
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

/// Comentario de una tarea importada.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct ImportComment {
    /// Autor (nombre o usuario); sin él, quien importa.
    #[serde(default)]
    pub author: Option<String>,
    pub text: String,
    #[serde(default)]
    pub date: Option<String>,
}

/// Una tarea para `import_tasks` (herramienta MCP): como una fila de CSV, en JSON.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportTask {
    /// Id en el sistema de origen: lo usan `parent` de otras tareas y el informe (`ids`).
    #[serde(default)]
    pub key: Option<String>,
    /// Tarea padre de esta misma importación (su `key` o su título).
    #[serde(default)]
    pub parent: Option<String>,
    /// Tarea padre que ya existe en Elyptia (id), p. ej. de una llamada anterior.
    #[serde(default)]
    pub parent_id: Option<i64>,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub list: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub done: Option<bool>,
    #[serde(default)]
    pub priority: Option<Value>,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub completed_at: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub assignees: Vec<String>,
    #[serde(default)]
    pub points: Option<f64>,
    #[serde(default)]
    pub sprint: Option<String>,
    #[serde(default)]
    pub fields: BTreeMap<String, Value>,
    #[serde(default)]
    pub time: Vec<ImportTime>,
    #[serde(default)]
    pub comments: Vec<ImportComment>,
}

/// Una fila ya interpretada (de un CSV o de la herramienta MCP `import_tasks`).
#[derive(Debug, Default)]
pub(crate) struct Row {
    pub line: usize,
    pub title: String,
    pub description: Option<String>,
    pub status: Option<String>,
    pub done: bool,
    pub priority: Option<i64>,
    pub due: Option<String>,
    pub start: Option<String>,
    pub tags: Vec<String>,
    /// Nombres o usuarios; los que no son miembros pasan a ser personas sin acceso.
    pub people: Vec<String>,
    pub list: Option<String>,
    pub folder: Option<String>,
    pub points: Option<f64>,
    pub sprint: Option<String>,
    pub id: Option<String>,
    pub parent: Option<String>,
    /// Tarea padre que ya existe en Elyptia.
    pub parent_task: Option<i64>,
    pub created: Option<String>,
    pub completed: Option<String>,
    pub fields: BTreeMap<String, Value>,
    pub time: Vec<ImportTime>,
    pub comments: Vec<ImportComment>,
}

/// Duración en minutos: «1h 30m», «2h», «45m», «1:30», o un número (milisegundos si la columna es
/// de ClickUp, «Time Spent»; si no, minutos).
fn parse_minutes(header: &str, v: &str) -> Option<i64> {
    let v = v.trim().to_lowercase();
    if let Some((h, m)) = v.split_once(':') {
        return Some(h.trim().parse::<i64>().ok()? * 60 + m.trim().parse::<i64>().ok()?);
    }
    if v.chars().any(|c| c.is_alphabetic()) {
        let mut total = 0f64;
        let mut num = String::new();
        let mut any = false;
        for c in v.chars() {
            if c.is_ascii_digit() || c == '.' || c == ',' {
                num.push(if c == ',' { '.' } else { c });
                continue;
            }
            if num.is_empty() {
                continue;
            }
            let n: f64 = num.parse().ok()?;
            num.clear();
            match c {
                'd' => total += n * 8.0 * 60.0,
                'h' => total += n * 60.0,
                'm' => total += n,
                's' => total += n / 60.0,
                ' ' => {
                    num = n.to_string();
                    continue;
                }
                _ => return None,
            }
            any = true;
        }
        return (any && num.is_empty()).then(|| total.round() as i64);
    }
    let n: f64 = v.replace(',', ".").parse().ok()?;
    let ms = matches!(norm(header).as_str(), "time spent" | "time tracked" | "tracked time");
    Some(if ms { (n / 60_000.0).round() as i64 } else { n.round() as i64 })
}

/// Comentarios de una celda: un JSON (lista de textos u objetos con texto, autor y fecha) o un
/// texto (un solo comentario).
fn parse_comments(v: &str) -> Vec<ImportComment> {
    let t = v.trim();
    if t.starts_with('[') {
        if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(t) {
            let text_of = |o: &Value| ["text", "comment_text", "comment", "body"].iter().find_map(|k| o.get(*k).and_then(Value::as_str).map(str::to_string));
            let who = |o: &Value| {
                ["by", "author", "user", "username"].iter().find_map(|k| match o.get(*k) {
                    Some(Value::String(s)) => Some(s.clone()),
                    Some(Value::Object(u)) => u.get("username").or(u.get("name")).and_then(Value::as_str).map(str::to_string),
                    _ => None,
                })
            };
            let when = |o: &Value| match o.get("date").or(o.get("created_at")) {
                Some(Value::String(s)) => parse_flexible_date(s),
                Some(Value::Number(n)) => parse_flexible_date(&n.to_string()),
                _ => None,
            };
            return items
                .iter()
                .filter_map(|it| match it {
                    Value::String(s) => Some(ImportComment { text: s.clone(), ..Default::default() }),
                    o @ Value::Object(_) => text_of(o).map(|text| ImportComment { text, author: who(o), date: when(o) }),
                    _ => None,
                })
                .filter(|c| !c.text.trim().is_empty())
                .collect();
        }
    }
    if t.is_empty() { Vec::new() } else { vec![ImportComment { text: t.to_string(), ..Default::default() }] }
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
        let mut bad_dates = 0;
        let mut bad_times = 0;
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
                            if !r.people.iter().any(|p| norm(p) == norm(&who)) {
                                r.people.push(who);
                            }
                        }
                    }
                    CsvRole::TimeSpent => match parse_minutes(&col.name, v) {
                        Some(m) if m > 0 => r.time.push(ImportTime { minutes: m, ..Default::default() }),
                        Some(_) => {}
                        None => bad_times += 1,
                    },
                    CsvRole::Comments => r.comments.extend(parse_comments(v)),
                    CsvRole::List => r.list = Some(v.to_string()),
                    CsvRole::Folder => r.folder = Some(v.to_string()),
                    CsvRole::Points => r.points = v.replace(',', ".").parse().ok(),
                    CsvRole::Sprint => r.sprint = Some(v.to_string()),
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
        if bad_times > 0 {
            report.warnings.push(format!("{bad_times} tiempos registrados no se entendieron (p. ej. «1h 30m»)."));
        }
        self.create_rows(a, &space, opts.list_id, rows, dry_run, &mut report, "CSV").await?;
        report.ids.clear();
        Ok(report)
    }

    /// Importa tareas dadas en JSON (herramienta MCP `import_tasks`): igual que un CSV, con
    /// listas, estados, subtareas, personas sin acceso, tiempo y comentarios.
    pub async fn import_tasks(&self, a: &Actor, space_id: i64, list_id: Option<i64>, tasks: Vec<ImportTask>, dry_run: bool, source: &str) -> Result<CsvReport> {
        self.require_space(a, space_id).await?;
        if tasks.is_empty() {
            return Err(Error::Invalid("no hay tareas que importar".into()));
        }
        if tasks.len() > MAX_ROWS {
            return Err(Error::Invalid(format!("demasiadas tareas ({}; máx. {MAX_ROWS})", tasks.len())));
        }
        let space = self
            .tree(a)
            .await?
            .into_iter()
            .find(|s| s.space.id == space_id)
            .ok_or_else(|| Error::NotFound(format!("espacio {space_id}")))?;
        if let Some(l) = list_id {
            if !space.lists.iter().any(|x| x.list.id == l) {
                return Err(Error::Invalid("la lista no es de ese espacio".into()));
            }
        }
        let mut report = CsvReport { dry_run, rows: tasks.len(), ..Default::default() };
        let (mut bad_dates, mut bad_priority) = (0, 0);
        let mut unknown_fields: Vec<String> = Vec::new();
        let mut rows = Vec::new();
        for (i, t) in tasks.into_iter().enumerate() {
            let line = i + 1;
            if t.title.trim().is_empty() {
                report.errors.push(format!("Tarea {line}: sin título, se omite."));
                continue;
            }
            let mut date = |v: &Option<String>| {
                let v = v.as_deref().map(str::trim).filter(|v| !v.is_empty())?;
                let d = parse_flexible_date(v);
                if d.is_none() {
                    bad_dates += 1;
                }
                d
            };
            let (due, start, created, completed) = (date(&t.due_date), date(&t.start_date), date(&t.created_at), date(&t.completed_at));
            let priority = match &t.priority {
                None | Some(Value::Null) => None,
                Some(p) => {
                    let parsed = parse_priority(p);
                    if parsed.is_none() {
                        bad_priority += 1;
                    }
                    parsed
                }
            };
            let mut fields = BTreeMap::new();
            for (name, v) in t.fields {
                match space.fields.iter().find(|f| norm(&f.name) == norm(&name)) {
                    Some(f) => {
                        fields.insert(f.name.clone(), v);
                    }
                    None => {
                        if !unknown_fields.contains(&name) {
                            unknown_fields.push(name);
                        }
                    }
                }
            }
            rows.push(Row {
                line,
                title: t.title.trim().to_string(),
                description: t.description.filter(|d| !d.trim().is_empty()),
                status: t.status.filter(|s| !s.trim().is_empty()),
                done: t.done.unwrap_or(false) || completed.is_some(),
                priority,
                due,
                start,
                tags: t.tags.into_iter().filter(|x| !x.trim().is_empty()).collect(),
                people: t.assignees.into_iter().filter(|x| !x.trim().is_empty()).collect(),
                list: t.list.filter(|l| !l.trim().is_empty()),
                folder: t.folder.filter(|f| !f.trim().is_empty()),
                points: t.points,
                sprint: t.sprint,
                id: t.key,
                parent: t.parent,
                parent_task: t.parent_id,
                created,
                completed,
                fields,
                time: t.time.into_iter().filter(|x| x.minutes > 0).collect(),
                comments: t.comments.into_iter().filter(|c| !c.text.trim().is_empty()).collect(),
            });
        }
        if bad_dates > 0 {
            report.warnings.push(format!("{bad_dates} fechas no se entendieron y se dejan vacías."));
        }
        if bad_priority > 0 {
            report.warnings.push(format!("{bad_priority} prioridades no se entendieron (urgent, high, normal, low)."));
        }
        if !unknown_fields.is_empty() {
            report.warnings.push(format!("Campos que no existen en el espacio (créalos antes con create_field): {}.", unknown_fields.join(", ")));
        }
        self.create_rows(a, &space, list_id, rows, dry_run, &mut report, source).await?;
        Ok(report)
    }

    /// Crea (o con `dry_run`, solo calcula) las tareas interpretadas, con las listas, carpetas y
    /// estados que falten, las personas sin acceso, el tiempo y los comentarios.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn create_rows(
        &self,
        a: &Actor,
        space: &SpaceTree,
        target_list: Option<i64>,
        mut rows: Vec<Row>,
        dry_run: bool,
        report: &mut CsvReport,
        source: &str,
    ) -> Result<()> {
        let space_id = space.space.id;
        let opts = CsvOptions { space_id, list_id: target_list };

        // ---- Sprints y personas, por nombre ----
        let sprints = self.list_sprints(a, space_id).await?;
        let mut unknown_sprints: Vec<String> = Vec::new();
        let mut sprint_ids: Vec<Option<i64>> = Vec::new();
        for r in &rows {
            let id = r.sprint.as_ref().and_then(|v| {
                let found = sprints.iter().find(|s| norm(&s.name) == norm(v)).map(|s| s.id);
                if found.is_none() && !unknown_sprints.contains(v) {
                    unknown_sprints.push(v.clone());
                }
                found
            });
            sprint_ids.push(id);
        }
        if !unknown_sprints.is_empty() {
            report.warnings.push(format!("Sprints que no existen en el espacio (se omiten): {}.", unknown_sprints.join(", ")));
        }
        // Todas las personas mencionadas: responsables, tiempo y comentarios.
        let mut people: HashMap<String, Option<i64>> = HashMap::new();
        for m in &space.members {
            people.insert(norm(&m.name), Some(m.id));
            people.entry(norm(&m.username)).or_insert(Some(m.id));
        }
        let mentioned: Vec<String> = rows
            .iter()
            .flat_map(|r| {
                r.people
                    .iter()
                    .cloned()
                    .chain(r.time.iter().filter_map(|t| t.person.clone()))
                    .chain(r.comments.iter().filter_map(|c| c.author.clone()))
            })
            .collect();
        for name in mentioned {
            let key = norm(&name);
            if key.is_empty() || people.contains_key(&key) {
                continue;
            }
            if !report.people_created.iter().any(|p| norm(p) == key) {
                report.people_created.push(name.trim().to_string());
            }
            let id = if dry_run { None } else { Some(self.person_without_access(&name, space_id).await?.id) };
            people.insert(key, id);
        }
        let person = |name: &str| people.get(&norm(name)).copied().flatten();
        report.time_entries = rows.iter().map(|r| r.time.len()).sum();
        report.comments = rows.iter().map(|r| r.comments.len()).sum();
        for (r, sprint) in rows.iter_mut().zip(&sprint_ids) {
            r.sprint = sprint.map(|id| id.to_string());
        }

        // ---- Listas y estados ----
        let find_list = |name: &str| space.lists.iter().find(|l| norm(&l.list.name) == norm(name)).map(|l| l.list.id);
        let mut new_lists: Vec<(String, Option<String>)> = Vec::new();
        // Las subtareas van a la lista de su padre: no cuentan para crear listas ni estados.
        let is_sub = |r: &Row| r.parent.is_some() || r.parent_task.is_some();
        if opts.list_id.is_none() {
            for r in rows.iter().filter(|r| !is_sub(r) || r.list.is_some()) {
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
        for r in rows.iter().filter(|r| !is_sub(r)) {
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
            return Ok(());
        }

        // ---- Crear ----
        let imp = a.importing(source);
        let mut list_ids: HashMap<String, i64> = space.lists.iter().map(|l| (norm(&l.list.name), l.list.id)).collect();
        let mut folder_ids: HashMap<String, i64> = space.folders.iter().map(|f| (norm(&f.name), f.id)).collect();
        for (name, folder) in &new_lists {
            let folder_id = match folder {
                Some(f) => match folder_ids.get(&norm(f)) {
                    Some(id) => Some(*id),
                    None => {
                        let created = self.create_folder(a, NewFolder { space_id, name: f.clone() }).await?;
                        folder_ids.insert(norm(f), created.id);
                        Some(created.id)
                    }
                },
                None => None,
            };
            let l = self.create_list(a, NewList { space_id, name: name.clone(), folder_id }).await?;
            list_ids.insert(norm(name), l.list.id);
        }
        for (list_key, status) in &statuses_to_create {
            let list_id = list_ids[list_key];
            self.create_status(a, list_id, NewStatus { name: status.clone(), color: None, is_done: Some(false) }).await?;
        }

        // Padres antes que hijos: las filas sin padre primero.
        let (top, children): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(|r| r.parent.is_none() || r.parent_task.is_some());
        let mut created_by_key: HashMap<String, i64> = HashMap::new();
        let mut missing_parent = 0;
        for r in top.into_iter().chain(children) {
            let parent_id = match &r.parent {
                _ if r.parent_task.is_some() => r.parent_task,
                Some(p) => {
                    let found = created_by_key.get(&format!("id:{p}")).or_else(|| created_by_key.get(&format!("title:{}", norm(p)))).copied();
                    if found.is_none() {
                        missing_parent += 1;
                    }
                    found
                }
                None => None,
            };
            let list_id = match (opts.list_id, parent_id) {
                // La subtarea va a la lista de su padre: sus estados son los de esa lista.
                (_, Some(p)) => match self.get_task(a, p).await {
                    Ok(t) => t.list_id,
                    Err(e) => {
                        report.errors.push(format!("Fila {}: tarea padre {p}: {e}", r.line));
                        continue;
                    }
                },
                (Some(id), None) => id,
                (None, None) => {
                    let name = r.list.clone().unwrap_or_else(|| "Importadas".into());
                    match list_ids.get(&norm(&name)) {
                        Some(id) => *id,
                        None => {
                            let l = self.create_list(a, NewList { space_id, name: name.clone(), folder_id: None }).await?;
                            list_ids.insert(norm(&name), l.list.id);
                            report.lists_created.push(name);
                            l.list.id
                        }
                    }
                }
            };
            let mut statuses = self.statuses(a, list_id).await?;
            if let (Some(st), Some(_), false) = (&r.status, parent_id, r.done) {
                if !statuses.iter().any(|s| norm(&s.name) == norm(st)) && !DONE_WORDS.contains(&norm(st).as_str()) {
                    self.create_status(a, list_id, NewStatus { name: st.clone(), color: None, is_done: Some(false) }).await?;
                    statuses = self.statuses(a, list_id).await?;
                }
            }
            let status_id = match (&r.status, r.done) {
                (_, true) => statuses.iter().find(|s| s.is_done).map(|s| s.id),
                (Some(st), false) => statuses
                    .iter()
                    .find(|s| norm(&s.name) == norm(st))
                    .or_else(|| DONE_WORDS.contains(&norm(st).as_str()).then(|| statuses.iter().find(|s| s.is_done)).flatten())
                    .map(|s| s.id),
                (None, false) => None,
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
                sprint_id: r.sprint.as_deref().and_then(|s| s.parse().ok()),
                points: r.points.filter(|p| *p >= 0.0),
                assignees: {
                    let mut ids: Vec<i64> = Vec::new();
                    for id in r.people.iter().filter_map(|p| person(p)) {
                        if !ids.contains(&id) {
                            ids.push(id);
                        }
                    }
                    (!ids.is_empty()).then_some(ids)
                },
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
            // Tiempo: de la persona indicada, del primer responsable o de quien importa.
            let first = r.people.iter().find_map(|p| person(p)).unwrap_or(a.user_id);
            let day_of = |d: &Option<String>| d.as_deref().and_then(parse_flexible_date);
            for t in &r.time {
                let user = t.person.as_deref().and_then(person).unwrap_or(first);
                let day = day_of(&t.date).or(r.completed.clone()).or(r.created.clone()).unwrap_or_else(|| crate::today().to_string());
                let Ok(d) = NaiveDate::parse_from_str(&day, "%Y-%m-%d") else { continue };
                let start = chrono::Utc.from_utc_datetime(&d.and_hms_opt(9, 0, 0).expect("hora"));
                let end = start + chrono::Duration::minutes(t.minutes.clamp(1, 60 * 24 * 30));
                sqlx::query("INSERT INTO time_entries (task_id, user_id, started_at, ended_at, note, via) VALUES (?, ?, ?, ?, ?, ?)")
                    .bind(task.id)
                    .bind(user)
                    .bind(crate::auth::ts(start))
                    .bind(crate::auth::ts(end))
                    .bind(t.note.clone().unwrap_or_default())
                    .bind(&imp.via)
                    .execute(&self.pool)
                    .await?;
            }
            for c in &r.comments {
                let user = c.author.as_deref().and_then(person).unwrap_or(a.user_id);
                let name: String = sqlx::query_scalar("SELECT name FROM users WHERE id = ?").bind(user).fetch_one(&self.pool).await?;
                let when = day_of(&c.date).map(|d| format!("{d}T12:00:00.000Z"));
                sqlx::query(&format!(
                    "INSERT INTO comments (task_id, author, user_id, via, body, created_at) VALUES (?, ?, ?, ?, ?, COALESCE(?, {}))",
                    crate::db::NOW
                ))
                .bind(task.id)
                .bind(name)
                .bind(user)
                .bind(&imp.via)
                .bind(c.text.trim())
                .bind(when)
                .execute(&self.pool)
                .await?;
            }
            if let Some(id) = &r.id {
                created_by_key.insert(format!("id:{id}"), task.id);
                report.ids.insert(id.clone(), task.id);
            }
            created_by_key.entry(format!("title:{}", norm(&r.title))).or_insert(task.id);
            report.created += 1;
        }
        if missing_parent > 0 {
            report.warnings.push(format!("{missing_parent} subtareas no encontraron su tarea padre y se crean sueltas."));
        }
        report.errors.truncate(50);
        Ok(())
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
        db.create_field(&a, 1, NewField { name: "Horas".into(), kind: FieldKind::Number, options: vec![], ..Default::default() }).await.unwrap();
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
        assert_eq!(preview.people_created, ["fulano"], "los desconocidos serán personas sin acceso");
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
    async fn csv_de_clickup_con_personas_tiempo_y_comentarios() {
        let (db, a) = setup().await;
        let csv = "Task ID,Task Name,Status,Assignees,List Name,Date Created,Time Spent,Time Spent Text,Comments\n\
                   c1,Rediseño,complete,\"[Ana Pérez, Yo Mismo]\",Web,1765800000000,5400000,1h 30m,\"[{\"\"text\"\":\"\"Listo para revisar\"\",\"\"by\"\":\"\"Ana Pérez\"\",\"\"date\"\":1765900000000},{\"\"text\"\":\"\"Gracias\"\",\"\"by\"\":\"\"Yo Mismo\"\"}]\"\n\
                   c2,Textos,to do,[Luis],Web,,,,Revisar el tono\n";
        let opts = CsvOptions { space_id: 1, list_id: None };
        let preview = db.import_csv(&a, csv, opts.clone(), true).await.unwrap();
        assert_eq!(preview.people_created, ["Ana Pérez", "Luis"]);
        assert_eq!((preview.time_entries, preview.comments), (1, 3));
        assert!(db.list_users().await.unwrap().len() == 1, "la vista previa no crea personas");

        let r = db.import_csv(&a, csv, opts.clone(), false).await.unwrap();
        assert_eq!(r.created, 2, "{:?}", r.errors);
        let tasks = db.list_tasks(&a, TaskFilter { space_id: Some(1), include_done: Some(true), ..Default::default() }).await.unwrap();
        let t = tasks.iter().find(|t| t.title == "Rediseño").unwrap();
        let names: Vec<&str> = t.assignees.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"Ana Pérez") && names.contains(&"Yo Mismo"), "{names:?}");
        let ana = db.list_users().await.unwrap().into_iter().find(|u| u.name == "Ana Pérez").unwrap();
        assert!(!ana.can_login);
        assert_eq!(ana.username, "ana.perez");
        // Tiempo: 1 h 30 min de la primera responsable; comentarios con su autor
        let (user, mins): (i64, i64) = sqlx::query_as("SELECT user_id, CAST(round((julianday(ended_at) - julianday(started_at)) * 1440) AS INTEGER) FROM time_entries WHERE task_id = ?")
            .bind(t.id)
            .fetch_one(&db.pool)
            .await
            .unwrap();
        assert_eq!((user, mins), (ana.id, 90));
        let full = db.comments(&a, t.id).await.unwrap();
        let comments: Vec<(String, String)> = full.iter().map(|c| (c.author.clone(), c.body.clone())).collect();
        assert_eq!(comments, [("Ana Pérez".to_string(), "Listo para revisar".to_string()), ("Yo Mismo".to_string(), "Gracias".to_string())]);
        assert!(full[0].created_at.starts_with("2025-12-1"), "fecha original: {}", full[0].created_at);

        // Reimportar no duplica a las personas
        db.import_csv(&a, csv, opts, false).await.unwrap();
        assert_eq!(db.list_users().await.unwrap().len(), 3);

        // Sin acceso: no entra ni tiene tokens… hasta que se le pone contraseña
        assert!(db.verify_login("ana.perez", "lo-que-sea-largo").await.is_err());
        assert!(db.create_session(ana.id, "x").await.is_err());
        assert!(db.create_token(ana.id, NewToken { name: "t".into(), ..Default::default() }).await.is_err());
        db.set_password(ana.id, "contraseña-de-ana", None).await.unwrap();
        assert!(db.verify_login("ana.perez", "contraseña-de-ana").await.is_ok());
        // El modo «en este equipo» sigue usando a la persona de siempre
        assert_eq!(db.ensure_local_user("otro").await.unwrap().id, a.user_id);
    }

    #[test]
    fn duraciones_y_comentarios() {
        assert_eq!(parse_minutes("Time Spent", "5400000"), Some(90));
        assert_eq!(parse_minutes("Time Spent Text", "1h 30m"), Some(90));
        assert_eq!(parse_minutes("Tiempo registrado", "2h"), Some(120));
        assert_eq!(parse_minutes("Tiempo registrado", "45"), Some(45));
        assert_eq!(parse_minutes("x", "1:15"), Some(75));
        assert_eq!(parse_minutes("x", "1d 2h"), Some(600));
        assert_eq!(parse_minutes("x", "mucho"), None);
        assert_eq!(parse_comments("Hola").len(), 1);
        assert_eq!(parse_comments("[\"a\", \"b\"]").len(), 2);
        assert_eq!(split_multi("[Ana, Luis]"), ["Ana", "Luis"]);
    }

    #[tokio::test]
    async fn reimporta_el_csv_de_elyptia() {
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
