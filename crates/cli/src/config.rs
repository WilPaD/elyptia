//! Configuración de la CLI: `~/.config/elyptia/cli.json` (solo legible por el usuario).

use std::path::PathBuf;

use anyhow::Context;
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Dirección del servidor (p. ej. `https://elyptia.example.org`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// Usar la base de datos de este equipo (elegido con `elyptia login --local`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local: bool,
    /// Lista donde `elyptia add` crea las tareas si no se indica otra (id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_list: Option<i64>,
    /// Workspace seleccionado para los comandos (id; `None` = el primero del usuario).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<i64>,
}

pub fn path() -> PathBuf {
    if let Ok(p) = std::env::var("ELYPTIA_CLI_CONFIG") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    let config = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    let dir = config.join("elyptia");
    // La del nombre anterior del proyecto (~/.config/orbita), si la hay.
    let _ = elyptia_core::migrate_legacy_dir(&config.join("orbita"), &dir);
    dir.join("cli.json")
}

pub fn load() -> Config {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(c: &Config) -> anyhow::Result<()> {
    let p = path();
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("no se pudo crear {}", dir.display()))?;
    }
    let json = serde_json::to_string_pretty(c)?;
    write_private(&p, &json).with_context(|| format!("no se pudo guardar {}", p.display()))
}

/// El archivo guarda el token: solo lo puede leer su dueño.
#[cfg(unix)]
fn write_private(p: &std::path::Path, content: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(p)?;
    // Por si ya existía con otros permisos.
    std::fs::set_permissions(p, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    f.write_all(content.as_bytes())
}

#[cfg(not(unix))]
fn write_private(p: &std::path::Path, content: &str) -> std::io::Result<()> {
    std::fs::write(p, content)
}
