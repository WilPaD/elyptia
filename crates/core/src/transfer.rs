//! Exportar e importar.
//!
//! - **JSON completo** (`elyptia-export`, versión 1): cada espacio con todas sus tablas, columna a
//!   columna. Se puede volver a importar (en este u otro servidor) y es la base de la importación
//!   desde ClickUp y de «mover los datos de este equipo a un servidor».
//! - **CSV de tareas** para hojas de cálculo, y **docs en Markdown**.
//!
//! La importación nunca sobrescribe: crea espacios nuevos y traduce todos los ids (también los
//! que van dentro de JSON: menciones de los docs, campos de relación y persona, filtros de vistas,
//! sprint de los paneles, listas de las automatizaciones…).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::Utc;
use serde::Serialize;
use serde_json::{json, Map, Value};
use sqlx::sqlite::SqliteRow;
use sqlx::{Column, Row, SqliteConnection, TypeInfo, ValueRef};

use crate::auth::ts;
use crate::markdown;
use crate::models::*;
use crate::{Db, Error, Result};

pub const EXPORT_FORMAT: &str = "elyptia-export";
/// El de cuando el proyecto se llamaba «Orbita»: esas copias se siguen importando.
pub const LEGACY_EXPORT_FORMAT: &str = "orbita-export";
pub const EXPORT_VERSION: i64 = 1;

const TASKS_OF_SPACE: &str = "(SELECT t.id FROM tasks t JOIN lists l ON l.id = t.list_id WHERE l.space_id = ?1)";

/// Tablas de cada espacio, en el orden en que se importan, y cómo se eligen sus filas.
fn space_tables() -> Vec<(&'static str, String)> {
    let t = TASKS_OF_SPACE;
    vec![
        ("folders", "space_id = ?1".into()),
        ("lists", "space_id = ?1".into()),
        // Después de listas y carpetas: un campo puede ser de una de ellas.
        ("custom_fields", "space_id = ?1".into()),
        ("statuses", "list_id IN (SELECT id FROM lists WHERE space_id = ?1)".into()),
        ("sprints", "space_id = ?1".into()),
        ("tasks", "list_id IN (SELECT id FROM lists WHERE space_id = ?1)".into()),
        ("task_assignees", format!("task_id IN {t}")),
        ("task_dependencies", format!("task_id IN {t} AND depends_on IN {t}")),
        ("task_field_values", format!("task_id IN {t}")),
        ("comments", format!("task_id IN {t}")),
        ("time_entries", format!("task_id IN {t}")),
        ("reminders", format!("task_id IN {t}")),
        ("docs", "space_id = ?1".into()),
        ("doc_mentions", "doc_id IN (SELECT id FROM docs WHERE space_id = ?1)".into()),
        ("views", "list_id IN (SELECT id FROM lists WHERE space_id = ?1)".into()),
        ("automations", "space_id = ?1".into()),
        ("templates", "space_id = ?1".into()),
        ("dashboards", "space_id = ?1".into()),
        ("activity", "space_id = ?1".into()),
    ]
}

/// Columnas que apuntan a otra tabla: (tabla, columna, destino, ¿admite NULL si falta?).
/// Destinos especiales: "space" (el espacio importado) y "users".
const REFS: &[(&str, &str, &str, bool)] = &[
    ("custom_fields", "space_id", "space", false),
    ("custom_fields", "list_id", "lists", true),
    ("custom_fields", "folder_id", "folders", true),
    ("folders", "space_id", "space", false),
    ("lists", "space_id", "space", false),
    ("lists", "folder_id", "folders", true),
    ("statuses", "list_id", "lists", false),
    ("sprints", "space_id", "space", false),
    ("tasks", "list_id", "lists", false),
    ("tasks", "status_id", "statuses", false),
    ("tasks", "sprint_id", "sprints", true),
    ("tasks", "parent_id", "tasks", true),
    ("tasks", "created_by", "users", true),
    ("tasks", "updated_by", "users", true),
    ("task_assignees", "task_id", "tasks", false),
    ("task_assignees", "user_id", "users", false),
    ("task_dependencies", "task_id", "tasks", false),
    ("task_dependencies", "depends_on", "tasks", false),
    ("task_field_values", "task_id", "tasks", false),
    ("task_field_values", "field_id", "custom_fields", false),
    ("comments", "task_id", "tasks", false),
    ("comments", "user_id", "users", true),
    ("time_entries", "task_id", "tasks", false),
    ("time_entries", "user_id", "users", false),
    ("reminders", "task_id", "tasks", false),
    ("reminders", "user_id", "users", false),
    ("docs", "space_id", "space", false),
    ("docs", "parent_id", "docs", true),
    ("docs", "list_id", "lists", true),
    ("docs", "created_by", "users", true),
    ("docs", "updated_by", "users", true),
    ("doc_mentions", "doc_id", "docs", false),
    ("doc_mentions", "task_id", "tasks", false),
    ("views", "list_id", "lists", false),
    ("automations", "space_id", "space", false),
    ("automations", "list_id", "lists", true),
    ("templates", "space_id", "space", false),
    ("dashboards", "space_id", "space", false),
    ("activity", "space_id", "space", false),
    ("activity", "task_id", "tasks", true),
    ("activity", "user_id", "users", true),
];

/// Tablas sin id propio (relaciones): se insertan con `OR IGNORE` por si se repiten al unir usuarios.
const LINK_TABLES: &[&str] = &["task_assignees", "task_dependencies", "task_field_values", "doc_mentions"];

#[derive(Debug, Clone, Default, Serialize)]
pub struct ImportReport {
    /// Espacios creados (id y nombre).
    pub spaces: Vec<SpaceRef>,
    /// Filas importadas por tipo (tasks, docs…).
    pub counts: BTreeMap<String, i64>,
    pub warnings: Vec<String>,
    /// Personas sin acceso que se conservan (responsables, tiempo y comentarios).
    pub people: Vec<String>,
    /// Era solo una vista previa: no se guardó nada.
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SpaceRef {
    pub id: i64,
    pub name: String,
}

/// Una fila como objeto JSON (los tipos de SQLite pasan tal cual: entero, real, texto o nulo).
fn row_to_json(row: &SqliteRow) -> Result<Map<String, Value>> {
    let mut m = Map::new();
    for (i, col) in row.columns().iter().enumerate() {
        let raw = row.try_get_raw(i)?;
        let v = if raw.is_null() {
            Value::Null
        } else {
            match raw.type_info().name() {
                "INTEGER" | "BOOLEAN" => json!(row.try_get::<i64, _>(i)?),
                "REAL" => json!(row.try_get::<f64, _>(i)?),
                "TEXT" => json!(row.try_get::<String, _>(i)?),
                _ => continue,
            }
        };
        m.insert(col.name().to_string(), v);
    }
    Ok(m)
}

fn as_id(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

/// Ids viejos → nuevos, por tabla.
#[derive(Default)]
struct IdMaps {
    maps: HashMap<&'static str, HashMap<i64, i64>>,
}

impl IdMaps {
    fn get(&self, table: &str, old: i64) -> Option<i64> {
        self.maps.get(table).and_then(|m| m.get(&old)).copied()
    }
    fn set(&mut self, table: &'static str, old: i64, new: i64) {
        self.maps.entry(table).or_default().insert(old, new);
    }
}

impl Db {
    // =================================================================
    // Exportar
    // =================================================================

    /// Espacios que se exportan: uno (comprobando el acceso) o todos los del usuario.
    async fn export_space_ids(&self, a: &Actor, space_id: Option<i64>) -> Result<Vec<i64>> {
        match space_id {
            Some(s) => {
                self.require_space(a, s).await?;
                Ok(vec![s])
            }
            None => Ok(self.tree(a).await?.iter().map(|s| s.space.id).collect()),
        }
    }

    /// Exportación completa en JSON (reimportable).
    pub async fn export_json(&self, a: &Actor, space_id: Option<i64>) -> Result<Value> {
        let ids = self.export_space_ids(a, space_id).await?;
        let mut conn = self.pool.acquire().await?;
        let mut spaces = Vec::new();
        let mut user_ids: BTreeSet<i64> = BTreeSet::from([a.user_id]);
        for sid in ids {
            let space = sqlx::query("SELECT * FROM spaces WHERE id = ?").bind(sid).fetch_one(&mut *conn).await?;
            let mut tables = Map::new();
            for (table, cond) in space_tables() {
                let rows = sqlx::query(&format!("SELECT * FROM {table} WHERE {cond} ORDER BY rowid"))
                    .bind(sid)
                    .fetch_all(&mut *conn)
                    .await?;
                let mut out = Vec::with_capacity(rows.len());
                for r in &rows {
                    let obj = row_to_json(r)?;
                    for (t, col, target, _) in REFS {
                        if *t == table && *target == "users" {
                            if let Some(id) = obj.get(*col).and_then(as_id) {
                                user_ids.insert(id);
                            }
                        }
                    }
                    out.push(Value::Object(obj));
                }
                tables.insert(table.to_string(), Value::Array(out));
            }
            let members: Vec<(i64, String)> = sqlx::query_as("SELECT user_id, role FROM space_members WHERE space_id = ?")
                .bind(sid)
                .fetch_all(&mut *conn)
                .await?;
            user_ids.extend(members.iter().map(|(u, _)| *u));
            spaces.push(json!({
                "space": row_to_json(&space)?,
                "members": members.iter().map(|(u, r)| json!({ "user_id": u, "role": r })).collect::<Vec<_>>(),
                "tables": tables,
            }));
        }
        let mut users = Vec::new();
        for id in user_ids {
            if let Some((id, username, name, can_login)) = sqlx::query_as::<_, (i64, String, String, bool)>("SELECT id, username, name, can_login FROM users WHERE id = ?")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?
            {
                // Las personas sin acceso se marcan: al importar se conservan (sin acceso).
                let mut u = json!({ "id": id, "username": username, "name": name });
                if !can_login {
                    u["can_login"] = json!(false);
                }
                users.push(u);
            }
        }
        Ok(json!({
            "format": EXPORT_FORMAT,
            "version": EXPORT_VERSION,
            "app_version": env!("CARGO_PKG_VERSION"),
            "exported_at": ts(Utc::now()),
            "exported_by": a.user_id,
            "users": users,
            "spaces": spaces,
        }))
    }

    /// Tareas en CSV (UTF-8 con BOM, para que Excel respete los acentos).
    pub async fn export_tasks_csv(&self, a: &Actor, space_id: Option<i64>) -> Result<String> {
        let ids = self.export_space_ids(a, space_id).await?;
        let tree: Vec<SpaceTree> = self.tree(a).await?.into_iter().filter(|s| ids.contains(&s.space.id)).collect();
        let mut field_names: Vec<String> = Vec::new();
        for s in &tree {
            for f in &s.fields {
                if !field_names.iter().any(|n| n.eq_ignore_ascii_case(&f.name)) {
                    field_names.push(f.name.clone());
                }
            }
        }
        let sprints: HashMap<i64, String> = {
            let mut m = HashMap::new();
            for s in &tree {
                for sp in self.list_sprints(a, s.space.id).await? {
                    m.insert(sp.id, sp.name);
                }
            }
            m
        };
        let mut header: Vec<String> = [
            "ID", "Título", "Espacio", "Carpeta", "Lista", "Estado", "Terminada", "Prioridad", "Inicio", "Vencimiento",
            "Completada", "Etiquetas", "Responsables", "Puntos", "Sprint", "Tarea padre", "Descripción", "Creada", "Actualizada",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        header.extend(field_names.iter().cloned());
        let mut out = String::from("\u{feff}");
        out.push_str(&csv_line(&header));
        for s in &tree {
            for l in &s.lists {
                let folder = s.folders.iter().find(|f| Some(f.id) == l.list.folder_id).map(|f| f.name.clone()).unwrap_or_default();
                let tasks = self
                    .list_tasks(a, TaskFilter { list_id: Some(l.list.id), include_done: Some(true), limit: Some(5000), ..Default::default() })
                    .await?;
                for t in tasks {
                    let mut row = vec![
                        t.id.to_string(),
                        t.title.clone(),
                        s.space.name.clone(),
                        folder.clone(),
                        l.list.name.clone(),
                        t.status_name.clone(),
                        if t.is_done { "sí" } else { "no" }.into(),
                        priority_label(t.priority).into(),
                        t.start_date.clone().unwrap_or_default(),
                        t.due_date.clone().unwrap_or_default(),
                        t.completed_at.clone().unwrap_or_default(),
                        t.tags.join(", "),
                        t.assignees.iter().map(|u| u.username.clone()).collect::<Vec<_>>().join(", "),
                        t.points.map(|p| p.to_string()).unwrap_or_default(),
                        t.sprint_id.and_then(|id| sprints.get(&id).cloned()).unwrap_or_default(),
                        t.parent_id.map(|p| p.to_string()).unwrap_or_default(),
                        t.description.clone(),
                        t.created_at.clone(),
                        t.updated_at.clone(),
                    ];
                    for name in &field_names {
                        let value = s
                            .fields
                            .iter()
                            .find(|f| f.name.eq_ignore_ascii_case(name))
                            .and_then(|f| t.fields.get(&f.id.to_string()).map(|v| readable_value(f, v, &s.members)))
                            .unwrap_or_default();
                        row.push(value);
                    }
                    out.push_str(&csv_line(&row));
                }
            }
        }
        Ok(out)
    }

    /// Docs en Markdown: (ruta dentro del ZIP, contenido). Una carpeta por espacio.
    pub async fn export_docs_markdown(&self, a: &Actor, space_id: Option<i64>) -> Result<Vec<(String, String)>> {
        let ids = self.export_space_ids(a, space_id).await?;
        let tree = self.tree(a).await?;
        let mut files: Vec<(String, String)> = Vec::new();
        for sid in ids {
            let space_name = tree.iter().find(|s| s.space.id == sid).map(|s| s.space.name.clone()).unwrap_or_default();
            let dir = safe_file_name(&space_name);
            let docs = self.list_docs(a, Some(sid), None).await?;
            // Las subpáginas van en una carpeta con el nombre de su doc.
            let folder_of = |mut id: Option<i64>| {
                let mut parts = Vec::new();
                while let Some(p) = id {
                    let Some(d) = docs.iter().find(|d| d.id == p) else { break };
                    parts.push(safe_file_name(&d.title));
                    id = d.parent_id;
                }
                parts.reverse();
                parts.iter().map(|p| format!("/{p}")).collect::<String>()
            };
            for d in &docs {
                let doc = self.get_doc(a, d.id).await?;
                let base = safe_file_name(&doc.summary.title);
                let sub = folder_of(d.parent_id);
                let mut path = format!("{dir}{sub}/{base}.md");
                let mut n = 2;
                while files.iter().any(|(p, _)| p.eq_ignore_ascii_case(&path)) {
                    path = format!("{dir}{sub}/{base} ({n}).md");
                    n += 1;
                }
                files.push((path, doc.markdown));
            }
        }
        Ok(files)
    }

    // =================================================================
    // Importar un JSON de Elyptia
    // =================================================================

    /// Importa una exportación de Elyptia como espacios nuevos. Con `dry_run` lo hace todo dentro de
    /// una transacción y la deshace: así la vista previa da los recuentos reales.
    pub async fn import_json(&self, a: &Actor, data: &Value, dry_run: bool) -> Result<ImportReport> {
        if a.scope.is_limited() {
            return Err(Error::Forbidden("un token con límites no puede importar".into()));
        }
        if !matches!(data.get("format").and_then(Value::as_str), Some(EXPORT_FORMAT | LEGACY_EXPORT_FORMAT)) {
            return Err(Error::Invalid("no es una exportación de Elyptia (falta \"format\": \"elyptia-export\")".into()));
        }
        let version = data.get("version").and_then(Value::as_i64).unwrap_or(0);
        if !(1..=EXPORT_VERSION).contains(&version) {
            return Err(Error::Invalid(format!("versión de exportación no soportada: {version} (esta versión de Elyptia lee hasta la {EXPORT_VERSION})")));
        }
        let spaces = data.get("spaces").and_then(Value::as_array).ok_or_else(|| Error::Invalid("falta \"spaces\"".into()))?;
        if spaces.is_empty() {
            return Err(Error::Invalid("la exportación no tiene espacios".into()));
        }
        let me = self.get_user(a.user_id).await?;
        let mut report = ImportReport { dry_run, ..Default::default() };

        // Usuarios: un administrador conserva a las personas que existen aquí (mismo usuario);
        // el resto (y siempre, si no es administrador) pasan a ser quien importa.
        let mut users: HashMap<i64, i64> = HashMap::new();
        let mut kept: Vec<String> = Vec::new();
        let mut merged = 0;
        // Personas sin acceso: se buscan o crean dentro de la transacción (id viejo, nombre).
        let mut people: Vec<(i64, String)> = Vec::new();
        for u in data.get("users").and_then(Value::as_array).into_iter().flatten() {
            let Some(old) = u.get("id").and_then(as_id) else { continue };
            let username = u.get("username").and_then(Value::as_str).unwrap_or_default();
            if u.get("can_login").and_then(Value::as_bool) == Some(false) {
                let name = u.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).unwrap_or(username);
                people.push((old, name.to_string()));
                continue;
            }
            let target = if me.is_admin && !username.is_empty() {
                self.find_user(username).await?.map(|x| x.id)
            } else {
                None
            };
            match target {
                Some(id) if id != me.id => {
                    kept.push(username.to_string());
                    users.insert(old, id);
                }
                Some(id) => {
                    users.insert(old, id);
                }
                None => {
                    if username != me.username {
                        merged += 1;
                    }
                    users.insert(old, me.id);
                }
            }
        }
        if merged > 0 {
            report.warnings.push(format!(
                "{merged} {} de la exportación {} a tu nombre (sus cambios conservan la firma «vía …»).",
                if merged == 1 { "persona" } else { "personas" },
                if merged == 1 { "pasa" } else { "pasan" }
            ));
        }

        let mut columns: HashMap<&str, Vec<String>> = HashMap::new();
        for table in std::iter::once("spaces").chain(space_tables().iter().map(|(t, _)| *t)) {
            let cols: Vec<String> = sqlx::query_scalar(&format!("SELECT name FROM pragma_table_info('{table}')"))
                .fetch_all(&self.pool)
                .await?;
            columns.insert(table, cols);
        }

        let mut tx = self.pool.begin().await?;
        for (old, name) in &people {
            let id = crate::auth::find_or_create_person(&mut tx, name).await?;
            users.insert(*old, id);
            if !report.people.contains(name) {
                report.people.push(name.clone());
            }
        }
        for entry in spaces {
            let space = entry.get("space").and_then(Value::as_object).ok_or_else(|| Error::Invalid("espacio sin datos".into()))?;
            let name = space.get("name").and_then(Value::as_str).unwrap_or("Espacio importado").to_string();
            let mut row = space.clone();
            row.remove("id");
            // Los espacios importados van al workspace del que importa.
            row.insert("workspace_id".into(), json!(a.workspace_id.unwrap_or(1)));
            let pos: f64 = sqlx::query_scalar("SELECT COALESCE(MAX(position), 0) + 1 FROM spaces").fetch_one(&mut *tx).await?;
            row.insert("position".into(), json!(pos));
            row.insert("name".into(), json!(name));
            let space_id = insert_row(&mut tx, "spaces", &columns["spaces"], &row, false).await?.ok_or_else(|| Error::Invalid("no se pudo crear el espacio".into()))?;
            sqlx::query("INSERT INTO space_members (space_id, user_id, role) VALUES (?, ?, 'owner')")
                .bind(space_id)
                .bind(me.id)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                "INSERT OR IGNORE INTO workspace_members (workspace_id, user_id, role)
                 SELECT s.workspace_id, ?, CASE WHEN EXISTS
                     (SELECT 1 FROM workspace_members w WHERE w.workspace_id = s.workspace_id AND w.role = 'owner')
                     THEN 'member' ELSE 'owner' END
                 FROM spaces s WHERE s.id = ?",
            )
            .bind(me.id)
            .bind(space_id)
            .execute(&mut *tx)
            .await?;
            // Las personas conservadas siguen siendo miembros del espacio.
            for m in entry.get("members").and_then(Value::as_array).into_iter().flatten() {
                let Some(uid) = m.get("user_id").and_then(as_id).and_then(|old| users.get(&old).copied()) else { continue };
                if uid != me.id {
                    let role = if m.get("role").and_then(Value::as_str) == Some("owner") { "owner" } else { "editor" };
                    sqlx::query("INSERT OR IGNORE INTO space_members (space_id, user_id, role) VALUES (?, ?, ?)")
                        .bind(space_id)
                        .bind(uid)
                        .bind(role)
                        .execute(&mut *tx)
                        .await?;
                }
            }
            report.spaces.push(SpaceRef { id: space_id, name });

            let tables = entry.get("tables").and_then(Value::as_object).cloned().unwrap_or_default();
            let mut ids = IdMaps::default();
            // Tipo de cada campo (por id viejo), para traducir los valores de persona y relación.
            let field_kinds: HashMap<i64, String> = tables
                .get("custom_fields")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|f| Some((f.get("id").and_then(as_id)?, f.get("kind")?.as_str()?.to_string())))
                .collect();

            for (table, _) in space_tables() {
                let mut rows: Vec<Map<String, Value>> =
                    tables.get(table).and_then(Value::as_array).into_iter().flatten().filter_map(|r| r.as_object().cloned()).collect();
                // Tareas y docs: el padre antes que sus hijos (subtareas, subpáginas).
                if table == "tasks" || table == "docs" {
                    rows = parents_first(rows);
                }
                let mut skipped = 0;
                let mut done = 0;
                for mut row in rows {
                    let old_id = row.get("id").and_then(as_id);
                    let field_kind = (table == "task_field_values")
                        .then(|| row.get("field_id").and_then(as_id).and_then(|f| field_kinds.get(&f)).cloned())
                        .flatten();
                    if !remap_refs(table, &mut row, space_id, &ids, &users) {
                        skipped += 1;
                        continue;
                    }
                    remap_json_columns(table, &mut row, &ids, &users);
                    if let Some(kind) = field_kind {
                        remap_field_value(&mut row, &kind, &ids, &users);
                        // Persona o relación que no vino: el valor se descarta.
                        if row.get("value").is_some_and(Value::is_null) {
                            continue;
                        }
                    }
                    let link = LINK_TABLES.contains(&table);
                    match insert_row(&mut tx, table, &columns[table], &row, link).await? {
                        Some(new_id) => {
                            if let (Some(old), false) = (old_id, link) {
                                ids.set(table, old, new_id);
                            }
                            done += 1;
                        }
                        None if link => {}
                        None => skipped += 1,
                    }
                }
                if done > 0 {
                    *report.counts.entry(table.to_string()).or_default() += done;
                }
                if skipped > 0 && !LINK_TABLES.contains(&table) {
                    report.warnings.push(format!("{skipped} {} de «{table}» no se pudieron enlazar y se omitieron.", if skipped == 1 { "fila" } else { "filas" }));
                }
            }
            // Texto buscable de los docs (no se exporta: se recalcula).
            let docs: Vec<(i64, String)> = sqlx::query_as("SELECT id, content FROM docs WHERE space_id = ?").bind(space_id).fetch_all(&mut *tx).await?;
            for (id, content) in docs {
                let v: Value = serde_json::from_str(&content).unwrap_or_else(|_| markdown::empty_doc());
                sqlx::query("UPDATE docs SET content_text = ? WHERE id = ?").bind(markdown::plain_text(&v)).bind(id).execute(&mut *tx).await?;
            }
        }
        if !kept.is_empty() {
            kept.sort();
            kept.dedup();
            report.warnings.push(format!("Se conservan como autores y miembros: {}.", kept.join(", ")));
        }
        if dry_run {
            tx.rollback().await?;
            report.spaces.iter_mut().for_each(|s| s.id = 0);
        } else {
            tx.commit().await?;
        }
        Ok(report)
    }
}

/// Inserta una fila con las columnas que existan en la tabla de destino (sin `id`, que se genera).
/// Los valores nulos se omiten: la columna toma su valor por defecto (NULL o, p. ej., la fecha actual).
/// Devuelve el id nuevo, o `None` si `OR IGNORE` la descartó.
async fn insert_row(conn: &mut SqliteConnection, table: &str, columns: &[String], row: &Map<String, Value>, or_ignore: bool) -> Result<Option<i64>> {
    let cols: Vec<&String> = columns
        .iter()
        .filter(|c| c.as_str() != "id" && row.get(c.as_str()).is_some_and(|v| !v.is_null()))
        .collect();
    if cols.is_empty() {
        return Ok(None);
    }
    let sql = format!(
        "INSERT {}INTO {table} ({}) VALUES ({})",
        if or_ignore { "OR IGNORE " } else { "" },
        cols.iter().map(|c| format!("\"{c}\"")).collect::<Vec<_>>().join(", "),
        vec!["?"; cols.len()].join(", ")
    );
    let mut q = sqlx::query(&sql);
    for c in &cols {
        q = match &row[c.as_str()] {
            Value::Null => q.bind(None::<String>),
            Value::Bool(b) => q.bind(*b as i64),
            Value::Number(n) => match n.as_i64() {
                Some(i) => q.bind(i),
                None => q.bind(n.as_f64().unwrap_or(0.0)),
            },
            Value::String(s) => q.bind(s.clone()),
            other => q.bind(other.to_string()),
        };
    }
    let res = q.execute(&mut *conn).await?;
    Ok((res.rows_affected() > 0).then(|| res.last_insert_rowid()))
}

/// Traduce las referencias de una fila. `false` si falta una obligatoria.
fn remap_refs(table: &str, row: &mut Map<String, Value>, space_id: i64, ids: &IdMaps, users: &HashMap<i64, i64>) -> bool {
    for (t, col, target, nullable) in REFS {
        if *t != table {
            continue;
        }
        let Some(v) = row.get(*col) else { continue };
        if v.is_null() {
            continue;
        }
        let old = as_id(v);
        let new = match *target {
            "space" => Some(space_id),
            "users" => old.and_then(|o| users.get(&o).copied()),
            other => old.and_then(|o| ids.get(other, o)),
        };
        match (new, nullable) {
            (Some(n), _) => {
                row.insert(col.to_string(), json!(n));
            }
            (None, true) => {
                row.insert(col.to_string(), Value::Null);
            }
            (None, false) => return false,
        }
    }
    true
}

/// Ids dentro de columnas con JSON.
fn remap_json_columns(table: &str, row: &mut Map<String, Value>, ids: &IdMaps, users: &HashMap<i64, i64>) {
    let mut edit_json = |col: &str, f: &mut dyn FnMut(&mut Value)| {
        if let Some(Value::String(s)) = row.get(col) {
            if let Ok(mut v) = serde_json::from_str::<Value>(s) {
                f(&mut v);
                row.insert(col.to_string(), Value::String(v.to_string()));
            }
        }
    };
    match table {
        "docs" => edit_json("content", &mut |v| remap_mentions(v, ids)),
        "views" => edit_json("config", &mut |v| remap_view_config(v, ids, users)),
        "dashboards" => edit_json("widgets", &mut |v| {
            for w in v.as_array_mut().into_iter().flatten() {
                if let Some(old) = w.get("sprint_id").and_then(as_id) {
                    w["sprint_id"] = ids.get("sprints", old).map(|n| json!(n)).unwrap_or(Value::Null);
                }
            }
        }),
        "automations" => {
            edit_json("actions", &mut |v| {
                for act in v.as_array_mut().into_iter().flatten() {
                    if let Some(old) = act.get("list_id").and_then(as_id) {
                        act["list_id"] = ids.get("lists", old).map(|n| json!(n)).unwrap_or(Value::Null);
                    }
                }
            });
            edit_json("conditions", &mut |v| {
                for c in v.as_array_mut().into_iter().flatten() {
                    if c.get("field").and_then(Value::as_str) == Some("list") {
                        if let Some(old) = c.get("value").and_then(as_id) {
                            c["value"] = ids.get("lists", old).map(|n| json!(n)).unwrap_or(Value::Null);
                        }
                    }
                }
            });
        }
        _ => {}
    }
}

/// Valores de campos de persona (id de usuario) y relación (lista de ids de tarea).
/// `kind` es el tipo del campo, tomado antes de traducir su id.
fn remap_field_value(row: &mut Map<String, Value>, kind: &str, ids: &IdMaps, users: &HashMap<i64, i64>) {
    let Some(Value::String(raw)) = row.get("value") else { return };
    let Ok(v) = serde_json::from_str::<Value>(raw) else { return };
    let new = match kind {
        "person" => as_id(&v).and_then(|u| users.get(&u)).map(|n| json!(n)),
        "relation" => {
            let mapped: Vec<i64> = v.as_array().into_iter().flatten().filter_map(as_id).filter_map(|t| ids.get("tasks", t)).collect();
            (!mapped.is_empty()).then(|| json!(mapped))
        }
        _ => Some(v),
    };
    row.insert("value".into(), new.map(|n| Value::String(n.to_string())).unwrap_or(Value::Null));
}

/// Menciones de los docs: al id nuevo, o a texto si la tarea no vino.
fn remap_mentions(v: &mut Value, ids: &IdMaps) {
    if v.get("type").and_then(Value::as_str) == Some("mention") {
        let old = v.get("attrs").and_then(|a| a.get("id")).and_then(as_id);
        match old.and_then(|o| ids.get("tasks", o)) {
            Some(new) => v["attrs"]["id"] = json!(new.to_string()),
            None => {
                let label = v.get("attrs").and_then(|a| a.get("label")).and_then(Value::as_str).unwrap_or("tarea").to_string();
                *v = json!({ "type": "text", "text": format!("@{label}") });
            }
        }
        return;
    }
    if let Some(children) = v.get_mut("content").and_then(Value::as_array_mut) {
        for c in children {
            remap_mentions(c, ids);
        }
    }
}

/// Configuración de vistas: campos `cf:<id>` y responsables en los filtros.
fn remap_view_config(v: &mut Value, ids: &IdMaps, users: &HashMap<i64, i64>) {
    fn walk(v: &mut Value, ids: &IdMaps) {
        match v {
            Value::String(s) => {
                if let Some(old) = s.strip_prefix("cf:").and_then(|n| n.parse::<i64>().ok()) {
                    if let Some(new) = ids.get("custom_fields", old) {
                        *s = format!("cf:{new}");
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, ids)),
            Value::Object(o) => o.values_mut().for_each(|x| walk(x, ids)),
            _ => {}
        }
    }
    walk(v, ids);
    for f in v.get_mut("filters").and_then(Value::as_array_mut).into_iter().flatten() {
        if f.get("field").and_then(Value::as_str) == Some("assignee") {
            if let Some(val) = f.get_mut("value") {
                match val {
                    Value::Array(a) => {
                        for x in a.iter_mut() {
                            if let Some(n) = as_id(x).and_then(|u| users.get(&u)) {
                                *x = json!(n);
                            }
                        }
                    }
                    x => {
                        if let Some(n) = as_id(x).and_then(|u| users.get(&u)) {
                            *x = json!(n);
                        }
                    }
                }
            }
        }
    }
}

/// Tareas ordenadas para que cada padre se inserte antes que sus subtareas.
fn parents_first(rows: Vec<Map<String, Value>>) -> Vec<Map<String, Value>> {
    let ids: BTreeSet<i64> = rows.iter().filter_map(|r| r.get("id").and_then(as_id)).collect();
    let mut placed: BTreeSet<i64> = BTreeSet::new();
    let mut pending = rows;
    let mut out = Vec::with_capacity(pending.len());
    loop {
        let before = pending.len();
        let mut rest = Vec::new();
        for r in pending {
            let parent = r.get("parent_id").and_then(as_id);
            if parent.is_none_or(|p| placed.contains(&p) || !ids.contains(&p)) {
                if let Some(id) = r.get("id").and_then(as_id) {
                    placed.insert(id);
                }
                out.push(r);
            } else {
                rest.push(r);
            }
        }
        if rest.is_empty() || rest.len() == before {
            // Ciclos (no deberían existir): van al final y perderán el padre.
            out.extend(rest);
            return out;
        }
        pending = rest;
    }
}

fn priority_label(p: i64) -> &'static str {
    match p {
        1 => "Urgente",
        2 => "Alta",
        3 => "Normal",
        4 => "Baja",
        _ => "",
    }
}

/// Valor de un campo en texto (opción por nombre, persona por usuario…).
fn readable_value(f: &CustomField, v: &Value, members: &[Member]) -> String {
    match f.kind {
        FieldKind::Select => v.as_str().and_then(|id| f.options.iter().find(|o| o.id == id)).map(|o| o.name.clone()).unwrap_or_default(),
        FieldKind::Checkbox => if v.as_bool().unwrap_or(false) { "sí" } else { "no" }.into(),
        FieldKind::Person => as_id(v).and_then(|id| members.iter().find(|m| m.id == id)).map(|m| m.username.clone()).unwrap_or_default(),
        FieldKind::Relation => v.as_array().into_iter().flatten().filter_map(as_id).map(|i| format!("#{i}")).collect::<Vec<_>>().join(", "),
        _ => match v {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        },
    }
}

/// Nombre de archivo seguro (sin separadores ni caracteres que Windows no admite).
fn safe_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '-' } else { c })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        "Sin título".into()
    } else {
        trimmed.chars().take(120).collect()
    }
}

// ---------- CSV ----------

/// Una línea CSV (RFC 4180): comillas solo cuando hacen falta.
pub fn csv_line(fields: &[String]) -> String {
    let mut out = fields
        .iter()
        .map(|f| {
            if f.contains([',', '"', '\n', '\r']) || f.starts_with(' ') || f.ends_with(' ') {
                format!("\"{}\"", f.replace('"', "\"\""))
            } else {
                f.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(",");
    out.push_str("\r\n");
    out
}

/// Lee un CSV: detecta el separador (coma, punto y coma o tabulador), admite comillas con saltos
/// de línea dentro y quita el BOM.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first_line = text.lines().next().unwrap_or("");
    let sep = [',', ';', '\t'].into_iter().max_by_key(|c| first_line.matches(*c).count()).unwrap_or(',');
    let mut rows = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.is_empty() {
            quoted = true;
        } else if c == sep {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            if row.iter().any(|f| !f.trim().is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        if row.iter().any(|f| !f.trim().is_empty()) {
            rows.push(row);
        }
    }
    rows
}


/// Archivos (ruta, texto) en un ZIP: los docs exportados en Markdown.
pub fn zip_files(files: &[(String, String)]) -> zip::result::ZipResult<Vec<u8>> {
    use std::io::Write;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (path, content) in files {
            zip.start_file(path.as_str(), opts)?;
            zip.write_all(content.as_bytes())?;
        }
        if files.is_empty() {
            zip.start_file("LEEME.txt", opts)?;
            zip.write_all("No hay docs que exportar.\n".as_bytes())?;
        }
        zip.finish()?;
    }
    Ok(buf.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn setup() -> (Db, Actor) {
        let db = Db::open_in_memory().await.unwrap();
        let u = db.create_user(NewUser { username: "yo".into(), name: "Yo".into(), password: "contraseña-segura".into() }).await.unwrap();
        (db, Actor::user(u.id))
    }

    #[test]
    fn csv_ida_y_vuelta() {
        let line = csv_line(&["a".into(), "con, coma".into(), "con \"comillas\"".into(), "dos\nlíneas".into()]);
        assert_eq!(line, "a,\"con, coma\",\"con \"\"comillas\"\"\",\"dos\nlíneas\"\r\n");
        let rows = parse_csv(&format!("\u{feff}título,nota\r\n{line}\r\n\r\nx;y\n"));
        assert_eq!(rows[0], ["título", "nota"]);
        assert_eq!(rows[1], ["a", "con, coma", "con \"comillas\"", "dos\nlíneas"]);
        assert_eq!(rows[2], ["x;y"]);
        // Punto y coma (Excel en español)
        assert_eq!(parse_csv("Nombre;Estado\nUno;Hecho")[1], ["Uno", "Hecho"]);
    }

    #[test]
    fn nombres_de_archivo() {
        assert_eq!(safe_file_name("Plan: Q1/Q2?"), "Plan- Q1-Q2-");
        assert_eq!(safe_file_name("  .. "), "Sin título");
    }

    #[tokio::test]
    async fn exportar_e_importar_conserva_todo() {
        let (db, a) = setup().await;
        // Datos variados en el espacio 1
        let field = db
            .create_field(&a, 1, NewField { name: "Relacionada".into(), kind: FieldKind::Relation, options: vec![], ..Default::default() })
            .await
            .unwrap();
        let persona = db.create_field(&a, 1, NewField { name: "Revisor".into(), kind: FieldKind::Person, options: vec![], ..Default::default() }).await.unwrap();
        let folder = db.create_folder(&a, NewFolder { space_id: 1, name: "Clientes".into() }).await.unwrap();
        let list2 = db.create_list(&a, NewList { space_id: 1, name: "Acme".into(), folder_id: Some(folder.id) }).await.unwrap();
        let sprint = db
            .create_sprint(&a, 1, NewSprint { name: "S1".into(), start_date: "2026-12-01".into(), end_date: "2026-12-14".into(), goal: String::new() })
            .await
            .unwrap();
        let t1 = db.create_task(&a, NewTask { list_id: Some(1), title: "Uno".into(), sprint_id: Some(sprint.id), points: Some(3.0), assignees: Some(vec![a.user_id]), tags: Some(vec!["x".into()]), ..Default::default() }).await.unwrap();
        let sub = db.create_task(&a, NewTask { parent_id: Some(t1.id), title: "Sub".into(), ..Default::default() }).await.unwrap();
        let t2 = db
            .create_task(&a, NewTask {
                list_id: Some(list2.list.id),
                title: "Dos".into(),
                fields: Some(BTreeMap::from([("Relacionada".to_string(), json!([t1.id])), ("Revisor".to_string(), json!(a.user_id))])),
                ..Default::default()
            })
            .await
            .unwrap();
        db.add_dependency(&a, t2.id, t1.id).await.unwrap();
        db.add_comment(&a, t1.id, NewComment { body: "Hola".into() }).await.unwrap();
        db.add_time_entry(&a, t1.id, NewTimeEntry { minutes: 30, ..Default::default() }).await.unwrap();
        db.complete_task(&a, sub.id).await.unwrap();
        db.create_doc(&a, NewDoc { space_id: 1, title: "Plan".into(), markdown: Some(format!("Ver [@Uno](elyptia://task/{})", t1.id)), ..Default::default() }).await.unwrap();
        db.create_view(&a, 1, NewView { name: "Por relación".into(), kind: "list".into(), config: json!({ "group": format!("cf:{}", field.id), "filters": [] }) }).await.unwrap();
        db.create_dashboard(&a, 1, "Resumen", json!([{ "type": "sprint", "sprint_id": sprint.id }])).await.unwrap();
        db.create_automation(&a, 1, NewAutomation {
            name: "Mover".into(),
            list_id: None,
            trigger: json!({ "event": "task_completed" }),
            conditions: json!([]),
            actions: json!([{ "type": "move_to_list", "list_id": list2.list.id }]),
            enabled: true,
        })
        .await
        .unwrap();

        let export = db.export_json(&a, Some(1)).await.unwrap();
        assert_eq!(export["format"], EXPORT_FORMAT);
        let text = export.to_string();
        assert!(!text.contains("password"), "nunca contraseñas");

        // Vista previa: cuenta pero no guarda
        let preview = db.import_json(&a, &export, true).await.unwrap();
        assert!(preview.dry_run);
        assert_eq!(preview.counts["tasks"], 3);
        assert_eq!(db.tree(&a).await.unwrap().len(), 1);

        let r = db.import_json(&a, &export, false).await.unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let new_space = r.spaces[0].id;
        assert_ne!(new_space, 1);
        let tree = db.tree(&a).await.unwrap();
        let s2 = tree.iter().find(|s| s.space.id == new_space).unwrap();
        assert_eq!(s2.lists.len(), 2);
        assert_eq!(s2.folders[0].name, "Clientes");
        let tasks = db.list_tasks(&a, TaskFilter { space_id: Some(new_space), include_done: Some(true), ..Default::default() }).await.unwrap();
        let uno = tasks.iter().find(|t| t.title == "Uno").unwrap();
        let dos = tasks.iter().find(|t| t.title == "Dos").unwrap();
        let sub2 = tasks.iter().find(|t| t.title == "Sub").unwrap();
        assert_eq!(sub2.parent_id, Some(uno.id));
        assert!(sub2.is_done && sub2.completed_at.is_some());
        assert_eq!((uno.points, uno.tags.clone(), uno.assignees.len()), (Some(3.0), vec!["x".to_string()], 1));
        let new_sprint = db.list_sprints(&a, new_space).await.unwrap()[0].id;
        assert_eq!(uno.sprint_id, Some(new_sprint));
        // Campos: relación a la tarea nueva, persona al usuario
        let new_rel = s2.fields.iter().find(|f| f.name == "Relacionada").unwrap().id;
        let new_per = s2.fields.iter().find(|f| f.name == "Revisor").unwrap().id;
        assert_eq!(dos.fields[&new_rel.to_string()], json!([uno.id]));
        assert_eq!(dos.fields[&new_per.to_string()], json!(a.user_id));
        let _ = persona;
        // Dependencia, comentario, tiempo
        let d = db.task_detail(&a, dos.id).await.unwrap();
        assert_eq!(d.blocked_by[0].id, uno.id);
        let du = db.task_detail(&a, uno.id).await.unwrap();
        assert_eq!(du.comments[0].body, "Hola");
        assert_eq!(du.time_entries.len(), 1);
        assert_eq!(du.mentioned_in.len(), 1, "la mención apunta a la tarea nueva");
        // Doc con la mención traducida
        let doc = db.list_docs(&a, Some(new_space), None).await.unwrap()[0].id;
        assert!(db.get_doc(&a, doc).await.unwrap().markdown.contains(&format!("elyptia://task/{}", uno.id)));
        assert_eq!(db.list_docs(&a, Some(new_space), Some("Ver")).await.unwrap().len(), 1, "texto buscable recalculado");
        // Vista, panel y automatización con ids nuevos
        let new_list2 = s2.lists.iter().find(|l| l.list.name == "Acme").unwrap().list.id;
        let first_list = s2.lists.iter().find(|l| l.list.name != "Acme").unwrap().list.id;
        let views = db.list_views(&a, first_list).await.unwrap();
        assert_eq!(views[0].config["group"], json!(format!("cf:{new_rel}")));
        assert_eq!(db.list_dashboards(&a, new_space).await.unwrap()[0].widgets[0]["sprint_id"], json!(new_sprint));
        assert_eq!(db.list_automations(&a, new_space).await.unwrap()[0].actions[0]["list_id"], json!(new_list2));
        // Sin notificaciones nuevas por la importación
        assert!(db.inbox(&a, true, 50).await.unwrap().iter().all(|n| n.activity.space_id != new_space));
    }

    #[tokio::test]
    async fn importar_valida_y_respeta_limites() {
        let (db, a) = setup().await;
        assert!(matches!(db.import_json(&a, &json!({ "format": "otro" }), false).await, Err(Error::Invalid(_))));
        assert!(matches!(db.import_json(&a, &json!({ "format": EXPORT_FORMAT, "version": 99, "spaces": [] }), false).await, Err(Error::Invalid(_))));
        let export = db.export_json(&a, None).await.unwrap();
        let limited = a.clone().with_scope(Scope { read_only: false, spaces: Some(vec![1]) });
        assert!(matches!(db.import_json(&limited, &export, false).await, Err(Error::Forbidden(_))));
        // Otro usuario (no administrador): todo pasa a su nombre
        let ana = db.create_user(NewUser { username: "ana".into(), name: "Ana".into(), password: "contraseña-segura".into() }).await.unwrap();
        let r = db.import_json(&Actor::user(ana.id), &export, false).await.unwrap();
        assert_eq!(r.spaces.len(), 1);
        assert!(r.warnings[0].contains("a tu nombre"), "{:?}", r.warnings);
        // Una copia de cuando el proyecto se llamaba «Orbita» se sigue importando.
        let mut old = export.clone();
        old["format"] = json!(LEGACY_EXPORT_FORMAT);
        assert!(db.import_json(&a, &old, true).await.is_ok());
    }

    #[tokio::test]
    async fn csv_y_markdown() {
        let (db, a) = setup().await;
        db.create_task(&a, NewTask { list_id: Some(1), title: "Con, coma".into(), priority: Some(1), tags: Some(vec!["a".into(), "b".into()]), ..Default::default() }).await.unwrap();
        db.create_doc(&a, NewDoc { space_id: 1, title: "Plan/Q1".into(), markdown: Some("# Hola".into()), ..Default::default() }).await.unwrap();
        db.create_doc(&a, NewDoc { space_id: 1, title: "Plan/Q1".into(), markdown: Some("Otro".into()), ..Default::default() }).await.unwrap();
        let csv = db.export_tasks_csv(&a, None).await.unwrap();
        let rows = parse_csv(&csv);
        assert_eq!(rows[0][1], "Título");
        assert_eq!((rows[1][1].as_str(), rows[1][7].as_str(), rows[1][11].as_str()), ("Con, coma", "Urgente", "a, b"));
        let files = db.export_docs_markdown(&a, None).await.unwrap();
        let names: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
        assert_eq!(names, ["Personal/Plan-Q1.md", "Personal/Plan-Q1 (2).md"]);
        assert_eq!(files[0].1, "# Hola");
    }
}
