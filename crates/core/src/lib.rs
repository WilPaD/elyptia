//! Núcleo de Orbita: modelo de datos, acceso a SQLite, usuarios y permisos.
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
pub mod team;
mod sync;
mod work;

pub use db::Db;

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
