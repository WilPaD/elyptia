//! Núcleo de Elyptia: modelo de datos, acceso a SQLite, usuarios y permisos.
//! Lo comparten el servidor web, la app de escritorio y el servidor MCP.

mod activity;
mod advanced;
pub mod automations;
pub mod auth;
mod db;
mod error;
mod fields;
pub mod markdown;
pub mod models;
pub mod recurrence;
pub mod transfer;
pub mod csv_import;
pub mod push_store;
pub mod collab;
pub mod groups;
pub mod permissions;
pub mod team;
mod sync;
mod work;

pub use db::Db;
pub use groups::*;
pub use permissions::*;

/// Hoy en la zona horaria del servidor: las fechas de las tareas son días del calendario local
/// (en Docker se fija con la variable `TZ`).
pub fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

/// Día local (AAAA-MM-DD) de una marca de tiempo guardada en UTC.
pub fn local_day(ts: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(ts)
        .map(|t| t.with_timezone(&chrono::Local).date_naive().format("%Y-%m-%d").to_string())
        .unwrap_or_else(|_| ts.chars().take(10).collect())
}
pub use error::{Error, Result};
pub use models::*;

/// El proyecto se llamaba «Orbita». Si existe la carpeta antigua (`old`) y no la nueva (`new`), la
/// renombra, y dentro renombra la base `orbita.db` (con sus `-wal` y `-shm`) a `elyptia.db`. Las
/// copias de seguridad (`orbita-antes-de-….db`) se quedan como están. Si ya existe la nueva, no
/// hace nada.
pub fn migrate_legacy_dir(old: &std::path::Path, new: &std::path::Path) -> std::io::Result<()> {
    if new.exists() || !old.is_dir() {
        return Ok(());
    }
    std::fs::rename(old, new)?;
    for entry in std::fs::read_dir(new)? {
        let name = entry?.file_name();
        if let Some(rest) = name.to_str().and_then(|n| n.strip_prefix("orbita.db")) {
            std::fs::rename(new.join(&name), new.join(format!("elyptia.db{rest}")))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn migra_la_carpeta_del_nombre_anterior() {
        let base = std::env::temp_dir().join(format!("elyptia-migra-{}", std::process::id()));
        let (old, new) = (base.join("orbita"), base.join("elyptia"));
        std::fs::create_dir_all(&old).unwrap();
        for f in ["orbita.db", "orbita.db-wal", "orbita-antes-de-fase1.db", "cli.json"] {
            std::fs::write(old.join(f), f).unwrap();
        }
        super::migrate_legacy_dir(&old, &new).unwrap();
        assert!(!old.exists());
        assert_eq!(std::fs::read_to_string(new.join("elyptia.db")).unwrap(), "orbita.db");
        assert_eq!(std::fs::read_to_string(new.join("elyptia.db-wal")).unwrap(), "orbita.db-wal");
        assert!(new.join("orbita-antes-de-fase1.db").exists() && new.join("cli.json").exists());
        // Una vez migrada, no se toca aunque reaparezca la antigua.
        std::fs::create_dir_all(&old).unwrap();
        super::migrate_legacy_dir(&old, &new).unwrap();
        assert!(old.exists() && new.join("elyptia.db").exists());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
