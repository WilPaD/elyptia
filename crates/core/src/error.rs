#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// No existe, o el usuario no tiene acceso (se responde igual para no revelar nada).
    #[error("no encontrado: {0}")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    /// Falta iniciar sesión o las credenciales no son válidas.
    #[error("{0}")]
    Unauthorized(String),
    /// Tiene acceso pero no permiso para esta acción.
    #[error("{0}")]
    Forbidden(String),
    #[error("{0}")]
    TooManyAttempts(String),
    #[error("error de base de datos: {0}")]
    Db(#[from] sqlx::Error),
    #[error("error de migración: {0}")]
    Migrate(#[from] sqlx::migrate::MigrateError),
    #[error("error de E/S: {0}")]
    Io(#[from] std::io::Error),
    #[error("error interno: {0}")]
    Internal(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
