//! Importar desde ClickUp con su API (v2, y v3 para los docs) y un token personal (`pk_…`).
//!
//! Se descarga lo elegido (espacios, carpetas, listas con sus estados, tareas y subtareas, campos
//! personalizados, dependencias y, opcionalmente, comentarios y docs), se convierte al formato de
//! exportación de Elyptia y se importa con `Db::import_json`: así se reutiliza la traducción de ids
//! y todo entra en una sola transacción.
//!
//! La API permite 100 peticiones por minuto en los planes normales: se va a ese ritmo y, si
//! responde 429, se espera.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::TimeZone;
use elyptia_core::markdown;
use serde::Deserialize;
use serde_json::{json, Value};

pub const DEFAULT_BASE: &str = "https://api.clickup.com";

/// Cliente con ritmo limitado.
pub struct Client {
    base: String,
    token: String,
    gap: Duration,
    last: Mutex<Option<Instant>>,
    pub calls: Mutex<u32>,
}

impl Client {
    pub fn new(base: &str, token: &str) -> Self {
        let base = base.trim_end_matches('/').to_string();
        // Sin pausas contra un servidor local (pruebas).
        let gap = if base.starts_with("http://127.0.0.1") || base.starts_with("http://localhost") {
            Duration::ZERO
        } else {
            Duration::from_millis(650)
        };
        Client { base, token: token.trim().to_string(), gap, last: Mutex::new(None), calls: Mutex::new(0) }
    }

    fn agent() -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(60)))
            .http_status_as_error(false)
            .build()
            .into()
    }

    /// GET con el token; reintenta si se supera el límite de uso.
    pub fn get(&self, path: &str) -> Result<Value, String> {
        for attempt in 0..6 {
            {
                let mut last = self.last.lock().unwrap();
                if let Some(t) = *last {
                    let wait = self.gap.saturating_sub(t.elapsed());
                    if !wait.is_zero() {
                        std::thread::sleep(wait);
                    }
                }
                *last = Some(Instant::now());
            }
            *self.calls.lock().unwrap() += 1;
            let url = format!("{}{path}", self.base);
            let mut res = Self::agent()
                .get(&url)
                // Token personal: sin «Bearer».
                .header("Authorization", &self.token)
                .header("Content-Type", "application/json")
                .call()
                .map_err(|e| format!("no se pudo conectar con ClickUp: {e}"))?;
            let status = res.status().as_u16();
            if status == 429 {
                let reset = res
                    .headers()
                    .get("X-RateLimit-Reset")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.parse::<i64>().ok());
                let now = chrono::Utc::now().timestamp();
                let secs = match reset {
                    Some(r) if r > 1_000_000_000_000 => (r / 1000 - now).clamp(1, 120),
                    Some(r) if r > 1_000_000_000 => (r - now).clamp(1, 120),
                    _ => 30 * (attempt + 1),
                };
                std::thread::sleep(Duration::from_secs(secs as u64));
                continue;
            }
            let text = res.body_mut().read_to_string().unwrap_or_default();
            return match status {
                200 => serde_json::from_str(&text).map_err(|e| format!("respuesta de ClickUp no válida: {e}")),
                401 => Err("ClickUp no acepta el token: revisa que sea un token personal (pk_…) válido".into()),
                403 => Err(format!("ClickUp no da acceso a {path}")),
                404 => Err(format!("ClickUp no encuentra {path}")),
                _ => {
                    let msg = serde_json::from_str::<Value>(&text).ok().and_then(|v| v["err"].as_str().map(str::to_string)).unwrap_or(text);
                    Err(format!("ClickUp respondió {status}: {}", msg.chars().take(200).collect::<String>()))
                }
            };
        }
        Err("ClickUp sigue limitando las peticiones; inténtalo más tarde".into())
    }
}

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Milisegundos (número o texto) → marca de tiempo de Elyptia.
fn ms_to_ts(v: &Value) -> Option<String> {
    let ms = v.as_i64().or_else(|| v.as_str().and_then(|x| x.parse().ok()))?;
    chrono::Utc.timestamp_millis_opt(ms).single().map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

/// Milisegundos → día local AAAA-MM-DD.
fn ms_to_day(v: &Value) -> Option<String> {
    let ms = v.as_i64().or_else(|| v.as_str().and_then(|x| x.parse().ok()))?;
    chrono::Local.timestamp_millis_opt(ms).single().map(|t| t.date_naive().format("%Y-%m-%d").to_string())
}

// =====================================================================
// Vista previa
// =====================================================================

/// Usuario dueño del token y estructura de cada workspace (para elegir qué importar).
pub fn preview(c: &Client) -> Result<Value, String> {
    let user = c.get("/api/v2/user")?["user"].clone();
    let teams = c.get("/api/v2/team")?;
    let mut out = Vec::new();
    for t in teams["teams"].as_array().into_iter().flatten() {
        let tid = s(&t["id"]);
        let spaces = c.get(&format!("/api/v2/team/{tid}/space?archived=false"))?;
        let mut sp_out = Vec::new();
        for sp in spaces["spaces"].as_array().into_iter().flatten() {
            let sid = s(&sp["id"]);
            let lists = space_lists(c, &sid)?;
            let tasks: i64 = lists.iter().map(|l| l.task_count).sum();
            sp_out.push(json!({
                "id": sid,
                "name": s(&sp["name"]),
                "lists": lists.len(),
                "tasks": tasks,
            }));
        }
        out.push(json!({ "id": tid, "name": s(&t["name"]), "spaces": sp_out }));
    }
    Ok(json!({
        "user": { "username": s(&user["username"]), "email": s(&user["email"]) },
        "teams": out,
    }))
}

struct ListInfo {
    id: String,
    name: String,
    /// Carpeta (con las superiores: «Padre / Hija»).
    folder: Option<(String, String)>,
    task_count: i64,
}

fn count(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_str().and_then(|x| x.parse().ok())).unwrap_or(0)
}

/// Listas de un espacio: sin carpeta y de cada carpeta (las subcarpetas se aplanan con su ruta).
fn space_lists(c: &Client, space_id: &str) -> Result<Vec<ListInfo>, String> {
    let mut out = Vec::new();
    let folders = c.get(&format!("/api/v2/space/{space_id}/folder?archived=false"))?;
    let all: Vec<Value> = folders["folders"].as_array().cloned().unwrap_or_default();
    let name_of = |id: &str| all.iter().find(|f| s(&f["id"]) == id).map(|f| s(&f["name"]));
    for f in &all {
        let fid = s(&f["id"]);
        let mut path = s(&f["name"]);
        let mut parent = f.get("parent_folder").map(s).filter(|p| !p.is_empty());
        let mut guard = 0;
        while let (Some(p), true) = (parent.clone(), guard < 10) {
            if let Some(n) = name_of(&p) {
                path = format!("{n} / {path}");
            }
            parent = all.iter().find(|x| s(&x["id"]) == p).and_then(|x| x.get("parent_folder").map(s)).filter(|p| !p.is_empty());
            guard += 1;
        }
        let lists = c.get(&format!("/api/v2/folder/{fid}/list?archived=false"))?;
        for l in lists["lists"].as_array().into_iter().flatten() {
            out.push(ListInfo { id: s(&l["id"]), name: s(&l["name"]), folder: Some((fid.clone(), path.clone())), task_count: count(&l["task_count"]) });
        }
    }
    let lists = c.get(&format!("/api/v2/space/{space_id}/list?archived=false"))?;
    for l in lists["lists"].as_array().into_iter().flatten() {
        out.push(ListInfo { id: s(&l["id"]), name: s(&l["name"]), folder: None, task_count: count(&l["task_count"]) });
    }
    Ok(out)
}

// =====================================================================
// Importación
// =====================================================================

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct ImportRequest {
    pub token: String,
    pub team_id: String,
    pub space_ids: Vec<String>,
    #[serde(default)]
    pub include_comments: bool,
    #[serde(default)]
    pub include_docs: bool,
}

/// Progreso que ve la interfaz.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Progress {
    pub step: String,
    pub calls: u32,
}

/// Ids de Elyptia para la exportación que se construye (cada tabla con su contador).
#[derive(Default)]
struct Seq {
    next: HashMap<&'static str, i64>,
}

impl Seq {
    fn id(&mut self, table: &'static str) -> i64 {
        let n = self.next.entry(table).or_insert(0);
        *n += 1;
        *n
    }
}

/// Campo ya creado: id en la exportación, tipo de Elyptia y opciones (id, nombre).
type FieldEntry = (i64, String, Vec<(String, String)>);

/// Lo que se va reuniendo de ClickUp, ya con forma de filas de Elyptia.
struct Builder {
    seq: Seq,
    me: i64,
    owner: String,
    warnings: BTreeMap<String, i64>,
    /// Otras personas de ClickUp (id de ClickUp → id en la exportación, nombre): se importan
    /// como personas sin acceso.
    people: BTreeMap<String, (i64, String)>,
    /// Personas que aparecen en el espacio que se está construyendo (serán sus miembros).
    space_people: std::collections::BTreeSet<i64>,
}

impl Builder {
    fn warn(&mut self, msg: &str) {
        *self.warnings.entry(msg.to_string()).or_default() += 1;
    }

    /// Id en la exportación de un usuario de ClickUp (`{id, username, email}`): quien importa si es
    /// el dueño del token; si no, una persona sin acceso.
    fn person(&mut self, u: &Value) -> i64 {
        let id = s(&u["id"]);
        if id.is_empty() || id == self.owner {
            return self.me;
        }
        let name = [&u["username"], &u["email"]].iter().map(|v| s(v)).find(|n| !n.trim().is_empty()).unwrap_or_else(|| format!("Persona de ClickUp {id}"));
        let next = self.me + 1 + self.people.len() as i64;
        let pid = self.people.entry(id).or_insert((next, name)).0;
        self.space_people.insert(pid);
        pid
    }
}

/// Descarga y convierte. Devuelve la exportación de Elyptia y avisos de lo que no se pudo traer.
pub fn build_export(c: &Client, req: &ImportRequest, importer: (&str, &str), progress: &Arc<Mutex<Progress>>) -> Result<(Value, Vec<String>), String> {
    let set = |step: String| {
        let mut p = progress.lock().unwrap();
        p.step = step;
        p.calls = *c.calls.lock().unwrap();
    };
    set("Conectando con ClickUp…".into());
    let owner = c.get("/api/v2/user")?["user"].clone();
    let owner_id = s(&owner["id"]);
    let mut b = Builder { seq: Seq::default(), me: 1, owner: owner_id.clone(), warnings: BTreeMap::new(), people: BTreeMap::new(), space_people: Default::default() };
    let spaces_resp = c.get(&format!("/api/v2/team/{}/space?archived=false", req.team_id))?;
    let all_spaces: Vec<Value> = spaces_resp["spaces"].as_array().cloned().unwrap_or_default();

    // Ids de ClickUp → ids de la exportación, para enlazar entre espacios (docs, relaciones…)
    let mut space_of_list: HashMap<String, (usize, i64)> = HashMap::new(); // lista → (espacio, id)
    let mut space_of_folder: HashMap<String, usize> = HashMap::new();
    let mut task_ids: HashMap<String, (usize, i64)> = HashMap::new();
    let mut out_spaces: Vec<Value> = Vec::new();
    // Relaciones y dependencias se resuelven al final (pueden apuntar a tareas posteriores).
    let mut pending_relations: Vec<(usize, i64, i64, Vec<String>)> = Vec::new(); // (espacio, tarea, campo, ids CU)
    let mut pending_deps: Vec<(usize, String, String)> = Vec::new();
    let mut task_lists: Vec<(usize, String, String)> = Vec::new(); // (espacio, tarea CU, título)

    for (si, sp_id) in req.space_ids.iter().enumerate() {
        let sp = all_spaces.iter().find(|x| s(&x["id"]) == *sp_id).ok_or_else(|| format!("no existe el espacio {sp_id} en ese workspace"))?;
        let space_name = s(&sp["name"]);
        b.space_people.clear();
        set(format!("Espacio «{space_name}»: listas…"));
        let lists = space_lists(c, sp_id)?;
        let mut tables: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
        let mut folders: HashMap<String, i64> = HashMap::new();
        // Campos: id de ClickUp → (id en la exportación, tipo de Elyptia, opciones por orderindex)
        let mut fields: HashMap<String, FieldEntry> = HashMap::new();

        for (li, l) in lists.iter().enumerate() {
            let folder_id = match &l.folder {
                Some((fid, path)) => {
                    space_of_folder.insert(fid.clone(), si);
                    let next = folders.len() as f64 + 1.0;
                    Some(*folders.entry(path.clone()).or_insert_with(|| {
                        let id = b.seq.id("folders");
                        tables.entry("folders").or_default().push(json!({ "id": id, "space_id": 1, "name": path, "position": next }));
                        id
                    }))
                }
                None => None,
            };
            let list_id = b.seq.id("lists");
            space_of_list.insert(l.id.clone(), (si, list_id));
            tables.entry("lists").or_default().push(json!({ "id": list_id, "space_id": 1, "folder_id": folder_id, "name": l.name, "position": li as f64 + 1.0 }));

            // Estados de la lista (la lista suelta los trae; si no, los del espacio)
            set(format!("Espacio «{space_name}»: lista «{}»…", l.name));
            let detail = c.get(&format!("/api/v2/list/{}", l.id))?;
            let mut sts: Vec<Value> = detail["statuses"].as_array().cloned().filter(|a| !a.is_empty()).unwrap_or_else(|| sp["statuses"].as_array().cloned().unwrap_or_default());
            sts.sort_by_key(|x| count(&x["orderindex"]));
            let mut status_ids: HashMap<String, i64> = HashMap::new();
            let mut first_status = None;
            let mut done_status = None;
            for (i, st) in sts.iter().enumerate() {
                let name = s(&st["status"]);
                let is_done = matches!(st["type"].as_str(), Some("closed") | Some("done"));
                let id = b.seq.id("statuses");
                let color = st["color"].as_str().filter(|c| c.starts_with('#')).unwrap_or("#94a3b8");
                tables.entry("statuses").or_default().push(json!({ "id": id, "list_id": list_id, "name": capitalize(&name), "color": color, "position": i as f64 + 1.0, "is_done": is_done }));
                status_ids.insert(name.to_lowercase(), id);
                first_status.get_or_insert(id);
                if is_done {
                    done_status.get_or_insert(id);
                }
            }
            if first_status.is_none() || done_status.is_none() {
                for (name, done) in [("Por hacer", false), ("Hecho", true)] {
                    if (done && done_status.is_none()) || (!done && first_status.is_none()) {
                        let id = b.seq.id("statuses");
                        tables.entry("statuses").or_default().push(json!({ "id": id, "list_id": list_id, "name": name, "color": if done { "#22c55e" } else { "#94a3b8" }, "position": 100.0 + id as f64, "is_done": done }));
                        status_ids.insert(name.to_lowercase(), id);
                        if done { done_status = Some(id) } else { first_status = Some(id) }
                    }
                }
            }

            // Tareas (100 por página), con subtareas y cerradas
            let mut page = 0;
            loop {
                set(format!("Espacio «{space_name}»: tareas de «{}» (página {})…", l.name, page + 1));
                let resp = c.get(&format!(
                    "/api/v2/list/{}/task?page={page}&subtasks=true&include_closed=true&archived=false&include_markdown_description=true",
                    l.id
                ))?;
                for t in resp["tasks"].as_array().into_iter().flatten() {
                    let cu_id = s(&t["id"]);
                    if task_ids.contains_key(&cu_id) {
                        continue;
                    }
                    let id = b.seq.id("tasks");
                    task_ids.insert(cu_id.clone(), (si, id));
                    task_lists.push((si, cu_id.clone(), s(&t["name"])));
                    let st_name = t["status"]["status"].as_str().unwrap_or_default().to_lowercase();
                    let closed = matches!(t["status"]["type"].as_str(), Some("closed") | Some("done"));
                    let status_id = status_ids.get(&st_name).copied().or(if closed { done_status } else { first_status });
                    let priority = t["priority"].get("id").and_then(|p| p.as_i64().or_else(|| p.as_str().and_then(|x| x.parse().ok()))).filter(|p| (1..=4).contains(p)).unwrap_or(0);
                    let description = t["markdown_description"].as_str().filter(|x| !x.is_empty()).or(t["text_content"].as_str()).or(t["description"].as_str()).unwrap_or("").to_string();
                    let tags: Vec<String> = t["tags"].as_array().into_iter().flatten().map(|x| s(&x["name"])).filter(|x| !x.is_empty()).collect();
                    let creator = s(&t["creator"]["id"]);
                    let via = if creator.is_empty() || creator == b.owner { "ClickUp".to_string() } else { format!("ClickUp: {}", s(&t["creator"]["username"])) };
                    let completed = if closed { ms_to_ts(&t["date_done"]).or_else(|| ms_to_ts(&t["date_closed"])) } else { None };
                    let mut due = ms_to_day(&t["due_date"]);
                    let mut start = ms_to_day(&t["start_date"]);
                    if let (Some(s1), Some(d1)) = (&start, &due) {
                        if s1 > d1 {
                            std::mem::swap(&mut start, &mut due);
                        }
                    }
                    tables.entry("tasks").or_default().push(json!({
                        "id": id,
                        "list_id": list_id,
                        "parent_id": Value::Null,
                        "_cu_parent": t["parent"],
                        "status_id": status_id,
                        "title": s(&t["name"]),
                        "description": description,
                        "priority": priority,
                        "start_date": start,
                        "due_date": due,
                        "tags": json!(tags).to_string(),
                        "points": t["points"].as_f64(),
                        "position": t["orderindex"].as_str().and_then(|x| x.parse::<f64>().ok()).unwrap_or(id as f64),
                        "created_at": ms_to_ts(&t["date_created"]),
                        "updated_at": ms_to_ts(&t["date_updated"]),
                        "completed_at": completed,
                        "created_by": b.me,
                        "updated_by": b.me,
                        "created_via": via,
                        "updated_via": via,
                    }));
                    // Responsables: el dueño del token pasa a ser quien importa; el resto, personas sin acceso
                    for a in t["assignees"].as_array().into_iter().flatten() {
                        let uid = b.person(a);
                        tables.entry("task_assignees").or_default().push(json!({ "task_id": id, "user_id": uid }));
                    }
                    for d in t["dependencies"].as_array().into_iter().flatten() {
                        pending_deps.push((si, s(&d["task_id"]), s(&d["depends_on"])));
                    }
                    // Tiempo registrado: cada intervalo, de quien lo registró
                    if t["time_spent"].as_i64().unwrap_or(0) > 0 || t["time_spent"].as_str().is_some_and(|x| !x.is_empty() && x != "0") {
                        match c.get(&format!("/api/v2/task/{cu_id}/time")) {
                            Ok(resp) => {
                                for entry in resp["data"].as_array().into_iter().flatten() {
                                    let uid = b.person(&entry["user"]);
                                    for iv in entry["intervals"].as_array().into_iter().flatten() {
                                        let Some(start_ms) = s(&iv["start"]).parse::<i64>().ok() else { continue };
                                        let end_ms = s(&iv["end"]).parse::<i64>().ok().filter(|e| *e >= start_ms).unwrap_or_else(|| start_ms + s(&iv["time"]).parse::<i64>().unwrap_or(0).max(60_000));
                                        tables.entry("time_entries").or_default().push(json!({
                                            "id": b.seq.id("time_entries"),
                                            "task_id": id,
                                            "user_id": uid,
                                            "started_at": ms_to_ts(&json!(start_ms)),
                                            "ended_at": ms_to_ts(&json!(end_ms)),
                                            "note": "",
                                            "via": "ClickUp",
                                        }));
                                    }
                                }
                            }
                            Err(_) => b.warn("tareas cuyo tiempo registrado no se pudo leer"),
                        }
                    }
                    // Campos personalizados
                    for f in t["custom_fields"].as_array().into_iter().flatten() {
                        let Some(value) = f.get("value").filter(|v| !v.is_null()) else { continue };
                        let fid = s(&f["id"]);
                        let entry = match fields.get(&fid) {
                            Some(e) => e.clone(),
                            None => {
                                let Some((kind, options)) = field_kind(f) else {
                                    b.warn(&format!("campos de tipo «{}» no se importan", s(&f["type"])));
                                    continue;
                                };
                                let new_id = b.seq.id("custom_fields");
                                let opts_json: Vec<Value> = options.iter().map(|(oid, name)| json!({ "id": oid, "name": name })).collect();
                                tables.entry("custom_fields").or_default().push(json!({
                                    "id": new_id, "space_id": 1, "name": s(&f["name"]), "kind": kind,
                                    "options": json!(opts_json).to_string(), "position": new_id as f64,
                                }));
                                let e = (new_id, kind, options);
                                fields.insert(fid.clone(), e.clone());
                                e
                            }
                        };
                        let (field_id, kind, _) = entry;
                        match field_value(&kind, f, value, &b.owner) {
                            FieldValue::Ready(v) => tables
                                .entry("task_field_values")
                                .or_default()
                                .push(json!({ "task_id": id, "field_id": field_id, "value": v.to_string() })),
                            FieldValue::Relation(ids) => pending_relations.push((si, id, field_id, ids)),
                            FieldValue::Skip(why) => b.warn(why),
                        }
                    }
                    // Comentarios
                    if req.include_comments {
                        for cm in task_comments(c, &cu_id)? {
                            let user = s(&cm["user"]["username"]);
                            let mine = s(&cm["user"]["id"]) == b.owner;
                            let uid = b.person(&cm["user"]);
                            tables.entry("comments").or_default().push(json!({
                                "id": b.seq.id("comments"),
                                "task_id": id,
                                "user_id": uid,
                                "author": if mine { importer.1.to_string() } else { user.clone() },
                                "body": s(&cm["comment_text"]),
                                "created_at": ms_to_ts(&cm["date"]),
                                "via": if mine { "ClickUp".to_string() } else { format!("ClickUp: {user}") },
                            }));
                        }
                    }
                }
                if resp["last_page"].as_bool().unwrap_or(true) || resp["tasks"].as_array().is_none_or(|a| a.is_empty()) {
                    break;
                }
                page += 1;
            }
        }
        out_spaces.push(json!({
            "space": { "id": 1, "name": space_name, "color": sp["color"].as_str().filter(|c| c.starts_with('#')).unwrap_or("#14b8a6") },
            "members": std::iter::once(json!({ "user_id": b.me, "role": "owner" }))
                .chain(b.space_people.iter().map(|id| json!({ "user_id": id, "role": "editor" })))
                .collect::<Vec<_>>(),
            "tables": tables,
        }));
    }

    // Subtareas: el padre (de ClickUp) al id de la exportación, en el mismo espacio
    for (si, sp) in out_spaces.iter_mut().enumerate() {
        if let Some(tasks) = sp["tables"]["tasks"].as_array_mut() {
            for t in tasks {
                let parent = t.as_object_mut().and_then(|o| o.remove("_cu_parent")).map(|p| s(&p)).filter(|p| !p.is_empty());
                if let Some(p) = parent {
                    match task_ids.get(&p) {
                        Some((psi, pid)) if *psi == si => t["parent_id"] = json!(pid),
                        _ => b.warn("subtareas cuyo padre no se importó quedan como tareas sueltas"),
                    }
                }
            }
        }
    }
    for (si, task, field, cu_ids) in pending_relations {
        let ids: Vec<i64> = cu_ids.iter().filter_map(|x| task_ids.get(x).filter(|(s2, _)| *s2 == si).map(|(_, id)| *id)).collect();
        if ids.is_empty() {
            b.warn("relaciones con tareas de otros espacios no se importan");
            continue;
        }
        push(&mut out_spaces[si], "task_field_values", json!({ "task_id": task, "field_id": field, "value": json!(ids).to_string() }));
    }
    for (si, task, depends_on) in pending_deps {
        match (task_ids.get(&task), task_ids.get(&depends_on)) {
            (Some((a, t)), Some((b2, d))) if *a == si && *b2 == si => {
                push(&mut out_spaces[si], "task_dependencies", json!({ "task_id": t, "depends_on": d }))
            }
            _ => b.warn("dependencias con tareas de otros espacios no se importan"),
        }
    }
    let _ = task_lists;

    // Docs (v3): cada doc con sus páginas, en el espacio que corresponda
    if req.include_docs {
        set("Docs…".into());
        let mut cursor = String::new();
        loop {
            let path = format!(
                "/api/v3/workspaces/{}/docs?limit=100{}",
                req.team_id,
                if cursor.is_empty() { String::new() } else { format!("&cursor={cursor}") }
            );
            let resp = match c.get(&path) {
                Ok(r) => r,
                Err(e) => {
                    b.warn(&format!("los docs no se pudieron leer ({e})"));
                    break;
                }
            };
            for d in resp["docs"].as_array().into_iter().flatten() {
                if d["deleted"].as_bool().unwrap_or(false) || d["archived"].as_bool().unwrap_or(false) {
                    continue;
                }
                let pid = s(&d["parent"]["id"]);
                let target = match d["parent"]["type"].as_i64() {
                    Some(4) => req.space_ids.iter().position(|x| *x == pid),
                    Some(5) => space_of_folder.get(&pid).copied(),
                    Some(6) => space_of_list.get(&pid).map(|(si, _)| *si),
                    Some(1) => task_ids.get(&pid).map(|(si, _)| *si),
                    // Del workspace o de «Everything»: al primer espacio importado
                    _ => Some(0),
                };
                let Some(si) = target else { continue };
                set(format!("Doc «{}»…", s(&d["name"])));
                let pages = match c.get(&format!("/api/v3/workspaces/{}/docs/{}/pages?max_page_depth=-1&content_format=text/md", req.team_id, s(&d["id"]))) {
                    Ok(p) => p,
                    Err(_) => {
                        b.warn("docs cuyas páginas no se pudieron leer");
                        continue;
                    }
                };
                let mut flat = Vec::new();
                flatten_pages(&pages, &s(&d["name"]), &mut flat);
                if flat.is_empty() {
                    flat.push((s(&d["name"]), String::new()));
                }
                for (title, md) in flat {
                    let id = b.seq.id("docs");
                    let content = markdown::from_markdown(&md);
                    push(&mut out_spaces[si], "docs", json!({
                        "id": id, "space_id": 1, "title": title, "content": content.to_string(), "position": id as f64,
                        "created_by": b.me, "updated_by": b.me, "created_via": "ClickUp", "updated_via": "ClickUp",
                        "created_at": ms_to_ts(&d["date_created"]), "updated_at": ms_to_ts(&d["date_updated"]),
                    }));
                }
            }
            cursor = s(&resp["next_cursor"]);
            if cursor.is_empty() {
                break;
            }
        }
    }

    let export = json!({
        "format": elyptia_core::transfer::EXPORT_FORMAT,
        "version": elyptia_core::transfer::EXPORT_VERSION,
        "app_version": env!("CARGO_PKG_VERSION"),
        "users": std::iter::once(json!({ "id": b.me, "username": importer.0, "name": importer.1 }))
            .chain(b.people.values().map(|(id, name)| json!({ "id": id, "username": name, "name": name, "can_login": false })))
            .collect::<Vec<_>>(),
        "spaces": out_spaces,
    });
    let warnings = b.warnings.iter().map(|(w, n)| format!("{n} {w}.")).collect();
    set("Guardando en Elyptia…".into());
    Ok((export, warnings))
}

fn push(space: &mut Value, table: &str, row: Value) {
    let tables = space["tables"].as_object_mut().expect("tablas");
    tables.entry(table.to_string()).or_insert_with(|| json!([])).as_array_mut().expect("lista").push(row);
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Páginas (y subpáginas) de un doc: «Doc / Página».
fn flatten_pages(pages: &Value, prefix: &str, out: &mut Vec<(String, String)>) {
    for p in pages.as_array().into_iter().flatten() {
        let name = s(&p["name"]);
        let title = if name.is_empty() || name == prefix { prefix.to_string() } else { format!("{prefix} / {name}") };
        out.push((title.clone(), s(&p["content"])));
        flatten_pages(&p["pages"], &title, out);
    }
}

/// Comentarios de una tarea (25 por llamada, de los más nuevos a los más antiguos).
fn task_comments(c: &Client, task_id: &str) -> Result<Vec<Value>, String> {
    let mut all: Vec<Value> = Vec::new();
    let mut path = format!("/api/v2/task/{task_id}/comment");
    for _ in 0..40 {
        let resp = c.get(&path)?;
        let page: Vec<Value> = resp["comments"].as_array().cloned().unwrap_or_default();
        let n = page.len();
        let last = page.last().map(|x| (s(&x["date"]), s(&x["id"])));
        all.extend(page);
        match last {
            Some((date, id)) if n >= 25 => path = format!("/api/v2/task/{task_id}/comment?start={date}&start_id={id}"),
            _ => break,
        }
    }
    all.reverse();
    Ok(all)
}

/// Tipo de Elyptia para un campo de ClickUp, con sus opciones (id, nombre) si es de selección.
fn field_kind(f: &Value) -> Option<(String, Vec<(String, String)>)> {
    let kind = match f["type"].as_str()? {
        "drop_down" => {
            let mut opts: Vec<&Value> = f["type_config"]["options"].as_array()?.iter().collect();
            opts.sort_by_key(|o| count(&o["orderindex"]));
            let options = opts.iter().map(|o| (s(&o["id"]), s(&o["name"]))).collect();
            return Some(("select".into(), options));
        }
        "short_text" | "text" | "email" | "phone" | "labels" | "location" => "text",
        "number" | "currency" | "emoji" | "manual_progress" => "number",
        "date" => "date",
        "checkbox" => "checkbox",
        "url" => "url",
        "users" => "person",
        "tasks" => "relation",
        _ => return None,
    };
    Some((kind.into(), Vec::new()))
}

enum FieldValue {
    Ready(Value),
    Relation(Vec<String>),
    Skip(&'static str),
}

/// Valor de ClickUp → valor guardado en Elyptia.
fn field_value(kind: &str, f: &Value, v: &Value, owner: &str) -> FieldValue {
    use FieldValue::*;
    match (kind, f["type"].as_str().unwrap_or("")) {
        ("select", _) => {
            // El valor es el orderindex de la opción (a veces, su id).
            let opts = f["type_config"]["options"].as_array().cloned().unwrap_or_default();
            let found = opts.iter().find(|o| count(&o["orderindex"]) == count(v) && !v.is_string() || s(&o["id"]) == s(v) || (v.is_string() && s(&o["orderindex"]) == s(v)));
            match found {
                Some(o) => Ready(json!(s(&o["id"]))),
                None => Skip("valores de selección sin opción reconocible no se importan"),
            }
        }
        ("text", "labels") => {
            let opts = f["type_config"]["options"].as_array().cloned().unwrap_or_default();
            let names: Vec<String> = v
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|id| opts.iter().find(|o| s(&o["id"]) == s(id)).map(|o| s(&o["label"]).to_string()).filter(|x| !x.is_empty()))
                .collect();
            if names.is_empty() { Skip("etiquetas sin nombre no se importan") } else { Ready(json!(names.join(", "))) }
        }
        ("text", "location") => Ready(json!(s(&v["formatted_address"]))),
        ("text", _) => Ready(json!(s(v))),
        ("number", "manual_progress") => match v["current"].as_f64().or_else(|| v.as_f64()) {
            Some(n) => Ready(json!(n)),
            None => Skip("progresos sin valor no se importan"),
        },
        ("number", _) => match v.as_f64().or_else(|| v.as_str().and_then(|x| x.parse().ok())) {
            Some(n) => Ready(json!(n)),
            None => Skip("números no válidos no se importan"),
        },
        ("date", _) => match ms_to_day(v) {
            Some(d) => Ready(json!(d)),
            None => Skip("fechas no válidas no se importan"),
        },
        ("checkbox", _) => {
            let on = v.as_bool().unwrap_or_else(|| matches!(s(v).as_str(), "true" | "1"));
            if on { Ready(json!(true)) } else { Skip("casillas sin marcar (no hace falta guardarlas)") }
        }
        ("url", _) => {
            let u = s(v);
            if u.starts_with("http://") || u.starts_with("https://") { Ready(json!(u)) } else { Skip("URLs no válidas no se importan") }
        }
        ("person", _) => {
            let mine = v.as_array().into_iter().flatten().any(|u| s(&u["id"]) == owner);
            if mine { Ready(json!(1)) } else { Skip("campos de persona con otras personas no se importan") }
        }
        ("relation", _) => Relation(v.as_array().into_iter().flatten().map(|x| if x.is_object() { s(&x["id"]) } else { s(x) }).collect()),
        _ => Skip("valores de campos no reconocidos no se importan"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valores_de_campos() {
        let dd = json!({ "type": "drop_down", "type_config": { "options": [
            { "id": "o-b", "name": "Beta", "orderindex": 1 }, { "id": "o-a", "name": "Alfa", "orderindex": 0 }
        ] } });
        assert_eq!(field_kind(&dd).unwrap().1, [("o-a".to_string(), "Alfa".to_string()), ("o-b".to_string(), "Beta".to_string())]);
        assert!(matches!(field_value("select", &dd, &json!(1), "9"), FieldValue::Ready(v) if v == json!("o-b")));
        let labels = json!({ "type": "labels", "type_config": { "options": [{ "id": "l1", "label": "Rojo" }, { "id": "l2", "label": "Azul" }] } });
        assert!(matches!(field_value("text", &labels, &json!(["l2", "l1"]), "9"), FieldValue::Ready(v) if v == json!("Azul, Rojo")));
        let num = json!({ "type": "number" });
        assert!(matches!(field_value("number", &num, &json!("8"), "9"), FieldValue::Ready(v) if v == json!(8.0)));
        let users = json!({ "type": "users" });
        assert!(matches!(field_value("person", &users, &json!([{ "id": 9 }]), "9"), FieldValue::Ready(_)));
        assert!(matches!(field_value("person", &users, &json!([{ "id": 5 }]), "9"), FieldValue::Skip(_)));
        assert!(field_kind(&json!({ "type": "formula" })).is_none());
    }

    #[test]
    fn paginas_anidadas() {
        let pages = json!([{ "name": "Guía", "content": "# A", "pages": [{ "name": "Detalle", "content": "B", "pages": [] }] }]);
        let mut out = Vec::new();
        flatten_pages(&pages, "Manual", &mut out);
        assert_eq!(out, [("Manual / Guía".to_string(), "# A".to_string()), ("Manual / Guía / Detalle".to_string(), "B".to_string())]);
    }
}
