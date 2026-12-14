//! Dónde se ejecutan las órdenes: un servidor (MCP por HTTP con un token) o la base de datos
//! de este equipo (como `elyptia-mcp`). Ambos usan las mismas herramientas MCP, así que se
//! comportan igual: estados por nombre, "me", sprints, campos personalizados…

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{anyhow, bail, Context};
use elyptia_core::{Actor, Db};
use serde_json::{json, Value};

const USER_AGENT: &str = concat!("elyptia-cli/", env!("CARGO_PKG_VERSION"));

pub enum Backend {
    Remote { url: String, token: String },
    Local { db: Db, who: Actor, path: PathBuf, username: String },
}

impl Backend {
    pub async fn remote(url: &str, token: &str) -> Self {
        Backend::Remote { url: url.trim_end_matches('/').to_string(), token: token.trim().to_string() }
    }

    pub async fn local(path: Option<PathBuf>) -> anyhow::Result<Self> {
        let path = path.unwrap_or_else(Db::default_path);
        let db = Db::open(&path).await.with_context(|| format!("no se pudo abrir {}", path.display()))?;
        let user = db.ensure_local_user(&system_user()).await?;
        Ok(Backend::Local { who: Actor::via(user.id, "CLI"), db, path, username: user.username })
    }

    pub fn describe(&self) -> String {
        match self {
            Backend::Remote { url, .. } => format!("servidor {url}"),
            Backend::Local { path, username, .. } => format!("base local {} (como {username})", path.display()),
        }
    }

    /// Llama a una herramienta MCP y devuelve su resultado.
    pub async fn call(&self, tool: &str, args: Value) -> anyhow::Result<Value> {
        match self {
            Backend::Local { db, who, .. } => elyptia_mcp::call_tool(db, who, tool, args).await.map_err(|e| anyhow!(e)),
            Backend::Remote { url, token } => {
                let (url, token, tool) = (format!("{url}/mcp"), token.clone(), tool.to_string());
                tokio::task::spawn_blocking(move || remote_call(&url, &token, &tool, args)).await?
            }
        }
    }

    /// Usuario con el que se actúa (nombre para mostrar y usuario).
    pub async fn whoami(&self) -> anyhow::Result<(String, String)> {
        match self {
            Backend::Local { db, who, .. } => {
                let u = db.get_user(who.user_id).await?;
                Ok((u.name, u.username))
            }
            Backend::Remote { url, token } => {
                let (url, token) = (format!("{url}/api/v1/auth/me"), token.clone());
                let v = tokio::task::spawn_blocking(move || get_json(&url, &token)).await??;
                Ok((
                    v["name"].as_str().unwrap_or_default().to_string(),
                    v["username"].as_str().unwrap_or_default().to_string(),
                ))
            }
        }
    }
}

fn system_user() -> String {
    std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "yo".into())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .user_agent(USER_AGENT)
        .build()
        .into()
}

/// Mensaje de error de una respuesta no satisfactoria (`{"error": "…"}` de la API).
fn http_error(status: u16, body: &str) -> anyhow::Error {
    let msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"].as_str().map(str::to_string))
        .unwrap_or_else(|| body.chars().take(200).collect());
    match status {
        401 => anyhow!("{msg}. Comprueba el token (elyptia login)."),
        _ => anyhow!("el servidor respondió {status}: {msg}"),
    }
}

fn remote_call(url: &str, token: &str, tool: &str, args: Value) -> anyhow::Result<Value> {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": args } });
    let mut res = agent()
        .post(url)
        .header("Authorization", &format!("Bearer {token}"))
        .send_json(&body)
        .map_err(|e| anyhow!("no se pudo conectar con {url}: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string()?;
    if status >= 300 {
        return Err(http_error(status, &text));
    }
    let reply: Value = serde_json::from_str(&text).context("respuesta del servidor no válida")?;
    if let Some(e) = reply.get("error") {
        bail!("{}", e["message"].as_str().unwrap_or("error del servidor"));
    }
    elyptia_mcp::tool_result(&reply["result"]).map_err(|e| anyhow!(e))
}

fn get_json(url: &str, token: &str) -> anyhow::Result<Value> {
    let mut res = agent()
        .get(url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|e| anyhow!("no se pudo conectar con {url}: {e}"))?;
    let status = res.status().as_u16();
    let text = res.body_mut().read_to_string()?;
    if status >= 300 {
        return Err(http_error(status, &text));
    }
    Ok(serde_json::from_str(&text)?)
}
