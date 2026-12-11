//! Núcleo de Orbita: modelo de datos y acceso a SQLite.
//! Lo comparten el servidor web, la app de escritorio y el servidor MCP.

mod db;
mod error;
pub mod models;

pub use db::Db;
pub use error::{Error, Result};
pub use models::*;
