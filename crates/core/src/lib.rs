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
mod work;

pub use db::Db;
pub use error::{Error, Result};
pub use models::*;
