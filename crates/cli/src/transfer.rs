//! Exportar e importar desde la CLI: con un servidor por su API (`/api/v1/export`, `/import…`) o
//! directamente con la base de este equipo. El resultado es el mismo que en Ajustes › Importar y
//! exportar.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, Context};
use elyptia_clickup as clickup;
use serde_json::{json, Value};

use crate::backend::Backend;

/// Tamaño máximo de lo que se descarga o se sube (como el servidor).
const LIMIT: u64 = 256 * 1024 * 1024;

/// Formatos de exportación.
pub const FORMATS: [&str; 3] = ["json", "csv", "markdown"];

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        // Exportar o importar mucho puede tardar.
        .timeout_global(Some(Duration::from_secs(600)))
        .http_status_as_error(false)
        .user_agent(concat!("elyptia-cli/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Mensaje de error de la API (`{"error": "…"}`).
fn api_error(status: u16, body: &[u8]) -> anyhow::Error {
    let text = String::from_utf8_lossy(body);
    let msg = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| v["error"].as_str().map(str::to_string))
        .unwrap_or_else(|| text.chars().take(200).collect());
    match status {
        401 => anyhow!("{msg}. Comprueba el token (elyptia login)."),
        403 => anyhow!("{msg}"),
        _ => anyhow!("el servidor respondió {status}: {msg}"),
    }
}

/// Petición a la API del servidor. Devuelve el cuerpo y el nombre de archivo propuesto.
async fn http(url: &str, token: &str, workspace: Option<i64>, method: &'static str, path: &str, body: Option<(&'static str, Vec<u8>)>) -> anyhow::Result<(Vec<u8>, Option<String>)> {
    let (full, token) = (format!("{url}/api/v1{path}"), token.to_string());
    tokio::task::spawn_blocking(move || -> anyhow::Result<(Vec<u8>, Option<String>)> {
        let auth = format!("Bearer {token}");
        let ws = workspace.map(|w| w.to_string());
        let result = match (method, body) {
            ("GET", _) => {
                let mut req = agent().get(&full).header("Authorization", &auth);
                if let Some(w) = &ws {
                    req = req.header("X-Elyptia-Workspace", w);
                }
                req.call()
            }
            (_, Some((mime, bytes))) => {
                let mut req = agent().post(&full).header("Authorization", &auth).header("Content-Type", mime);
                if let Some(w) = &ws {
                    req = req.header("X-Elyptia-Workspace", w);
                }
                req.send(&bytes[..])
            }
            (_, None) => {
                let mut req = agent().post(&full).header("Authorization", &auth);
                if let Some(w) = &ws {
                    req = req.header("X-Elyptia-Workspace", w);
                }
                req.send_empty()
            }
        };
        let mut res = result.map_err(|e| anyhow!("no se pudo conectar con {full}: {e}"))?;
        let status = res.status().as_u16();
        let name = res
            .headers()
            .get("content-disposition")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split("filename=\"").nth(1))
            .map(|v| v.trim_end_matches('"').to_string());
        let bytes = res.body_mut().with_config().limit(LIMIT).read_to_vec()?;
        if status >= 300 {
            return Err(api_error(status, &bytes));
        }
        Ok((bytes, name))
    })
    .await?
}

async fn http_json(url: &str, token: &str, workspace: Option<i64>, method: &'static str, path: &str, body: Option<(&'static str, Vec<u8>)>) -> anyhow::Result<Value> {
    let (bytes, _) = http(url, token, workspace, method, path, body).await?;
    serde_json::from_slice(&bytes).context("respuesta del servidor no válida")
}

/// Nombre de archivo sin caracteres problemáticos (como el servidor).
fn slug(s: &str) -> String {
    let lower: String = s.chars().map(|c| if c.is_alphanumeric() { c.to_lowercase().next().unwrap_or(c) } else { '-' }).collect();
    let joined = lower.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if joined.is_empty() { "espacio".into() } else { joined.chars().take(40).collect() }
}

/// Exporta: (contenido, nombre de archivo propuesto).
pub async fn export(b: &Backend, format: &str, space: Option<(i64, String)>) -> anyhow::Result<(Vec<u8>, String)> {
    let ext = match format {
        "json" => "json",
        "csv" => "csv",
        "markdown" => "zip",
        other => anyhow::bail!("formato desconocido «{other}» (json, csv o markdown)"),
    };
    let fallback = format!(
        "elyptia-{}-{}.{ext}",
        space.as_ref().map(|(_, n)| slug(n)).unwrap_or_else(|| "todo".into()),
        chrono::Local::now().format("%Y-%m-%d")
    );
    let space_id = space.map(|(id, _)| id);
    match b {
        Backend::Remote { url, token, workspace } => {
            let q = match space_id {
                Some(id) => format!("/export?format={format}&space_id={id}"),
                None => format!("/export?format={format}"),
            };
            let (bytes, name) = http(url, token, *workspace, "GET", &q, None).await?;
            Ok((bytes, name.unwrap_or(fallback)))
        }
        Backend::Local { db, who, .. } => {
            let bytes = match format {
                "json" => serde_json::to_vec_pretty(&db.export_json(who, space_id).await?)?,
                "csv" => db.export_tasks_csv(who, space_id).await?.into_bytes(),
                _ => elyptia_core::transfer::zip_files(&db.export_docs_markdown(who, space_id).await?)?,
            };
            Ok((bytes, fallback))
        }
    }
}

/// Importa un export JSON de Elyptia (crea espacios nuevos).
pub async fn import_json(b: &Backend, data: Value, dry_run: bool) -> anyhow::Result<Value> {
    match b {
        Backend::Remote { url, token, workspace } => {
            let body = serde_json::to_vec(&data)?;
            http_json(url, token, *workspace, "POST", &format!("/import?dry_run={dry_run}"), Some(("application/json", body))).await
        }
        Backend::Local { db, who, .. } => Ok(serde_json::to_value(db.import_json(who, &data, dry_run).await?)?),
    }
}

/// Importa tareas desde un CSV.
pub async fn import_csv(b: &Backend, text: String, space_id: i64, list_id: Option<i64>, dry_run: bool) -> anyhow::Result<Value> {
    match b {
        Backend::Remote { url, token, workspace } => {
            let mut q = format!("/import/csv?space_id={space_id}&dry_run={dry_run}");
            if let Some(l) = list_id {
                q.push_str(&format!("&list_id={l}"));
            }
            http_json(url, token, *workspace, "POST", &q, Some(("text/csv; charset=utf-8", text.into_bytes()))).await
        }
        Backend::Local { db, who, .. } => {
            let opts = elyptia_core::csv_import::CsvOptions { space_id, list_id };
            Ok(serde_json::to_value(db.import_csv(who, &text, opts, dry_run).await?)?)
        }
    }
}

/// Dirección de la API de ClickUp (se puede cambiar para pruebas).
fn clickup_base() -> String {
    std::env::var("ELYPTIA_CLICKUP_API").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| clickup::DEFAULT_BASE.into())
}

/// Lo que hay en ClickUp (workspaces y espacios con sus tareas).
pub async fn clickup_preview(b: &Backend, cu_token: &str) -> anyhow::Result<Value> {
    match b {
        Backend::Remote { url, token, workspace } => {
            let body = serde_json::to_vec(&json!({ "token": cu_token }))?;
            http_json(url, token, *workspace, "POST", "/import/clickup/preview", Some(("application/json", body))).await
        }
        Backend::Local { .. } => {
            let (base, cu) = (clickup_base(), cu_token.to_string());
            tokio::task::spawn_blocking(move || clickup::preview(&clickup::Client::new(&base, &cu)))
                .await?
                .map_err(|e| anyhow!(e))
        }
    }
}

/// Importa de ClickUp; `on_progress` recibe el paso actual y las llamadas hechas.
pub async fn clickup_import(b: &Backend, req: clickup::ImportRequest, on_progress: impl Fn(&str, u32)) -> anyhow::Result<Value> {
    match b {
        Backend::Remote { url, token, workspace } => {
            let body = serde_json::to_vec(&req)?;
            let started = http_json(url, token, *workspace, "POST", "/import/clickup", Some(("application/json", body))).await?;
            let job = started["job_id"].as_str().ok_or_else(|| anyhow!("el servidor no devolvió el trabajo"))?.to_string();
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                let st = http_json(url, token, *workspace, "GET", &format!("/import/jobs/{job}"), None).await?;
                match st["status"].as_str() {
                    Some("done") => return Ok(st["report"].clone()),
                    Some("error") => anyhow::bail!("{}", st["error"].as_str().unwrap_or("la importación falló")),
                    _ => on_progress(st["step"].as_str().unwrap_or(""), st["calls"].as_u64().unwrap_or(0) as u32),
                }
            }
        }
        Backend::Local { db, who, .. } => {
            let user = db.get_user(who.user_id).await?;
            let progress = Arc::new(Mutex::new(clickup::Progress::default()));
            let (p2, base) = (progress.clone(), clickup_base());
            let task = tokio::task::spawn_blocking(move || {
                let c = clickup::Client::new(&base, &req.token);
                clickup::build_export(&c, &req, (&user.username, &user.name), &p2)
            });
            tokio::pin!(task);
            let built = loop {
                tokio::select! {
                    r = &mut task => break r?,
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {
                        let p = progress.lock().unwrap().clone();
                        on_progress(&p.step, p.calls);
                    }
                }
            };
            let (export, warnings) = built.map_err(|e| anyhow!(e))?;
            let mut report = db.import_json(who, &export, false).await?;
            report.warnings.retain(|w| !w.contains("a tu nombre"));
            report.warnings.extend(warnings);
            Ok(serde_json::to_value(report)?)
        }
    }
}
