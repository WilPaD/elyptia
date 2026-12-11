//! Núcleo de Orbita: modelo de datos, acceso a SQLite, usuarios y permisos.
//! Lo comparten el servidor web, la app de escritorio y el servidor MCP.

pub mod auth;
mod db;
mod error;
pub mod models;

pub use db::Db;
pub use error::{Error, Result};
pub use models::*;
