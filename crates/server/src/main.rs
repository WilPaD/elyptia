use std::path::PathBuf;

use clap::Parser;
use orbita_core::Db;
use tracing_subscriber::EnvFilter;

/// Servidor web de Orbita (API + interfaz).
#[derive(Parser)]
#[command(name = "orbita-server", version)]
struct Args {
    /// Dirección de escucha. Usa 0.0.0.0 solo detrás de un proxy con autenticación.
    #[arg(long, env = "ORBITA_HOST", default_value = "127.0.0.1")]
    host: String,
    #[arg(long, env = "ORBITA_PORT", default_value_t = 3000)]
    port: u16,
    /// Archivo SQLite (por defecto ~/.local/share/orbita/orbita.db).
    #[arg(long, env = "ORBITA_DB")]
    db: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let args = Args::parse();
    let path = args.db.unwrap_or_else(Db::default_path);
    let db = Db::open(&path).await?;

    let listener = tokio::net::TcpListener::bind((args.host.as_str(), args.port)).await?;
    tracing::info!("Base de datos: {}", path.display());
    tracing::info!("Orbita en http://{}", listener.local_addr()?);
    orbita_server::serve(db, listener).await?;
    Ok(())
}
