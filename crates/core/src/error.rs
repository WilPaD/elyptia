#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no encontrado: {0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    #[error("error de base de datos: {0}")]
    Db(#[from] sqlx::Error),
    #[error("error de migración: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("error de E/S: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
