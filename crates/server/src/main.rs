use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;

use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use elyptia_core::{Db, NewToken, NewUser};
use elyptia_server::{AppState, Options};
use tracing_subscriber::EnvFilter;

/// Servidor de Elyptia (API, MCP por HTTP e interfaz) y comandos de administración.
#[derive(Parser)]
#[command(name = "elyptia-server", version)]
struct Args {
    /// Archivo SQLite (por defecto ~/.local/share/elyptia/elyptia.db).
    #[arg(long, env = "ELYPTIA_DB", global = true)]
    db: Option<PathBuf>,
    /// Dirección de escucha. Usa 0.0.0.0 en Docker o detrás de un proxy con HTTPS.
    #[arg(long, env = "ELYPTIA_HOST", default_value = "127.0.0.1")]
    host: String,
    #[arg(long, env = "ELYPTIA_PORT", default_value_t = 3000)]
    port: u16,
    /// Dirección pública (p. ej. https://elyptia.example.org), para los enlaces de las notificaciones.
    #[arg(long, env = "ELYPTIA_PUBLIC_URL")]
    public_url: Option<String>,
    /// API de ClickUp (solo para pruebas).
    #[arg(long, env = "ELYPTIA_CLICKUP_API", hide = true)]
    clickup_api: Option<String>,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Inicia el servidor (lo que se hace sin subcomando).
    Serve,
    /// Gestiona cuentas.
    #[command(subcommand)]
    User(UserCmd),
    /// Gestiona tokens de API para agentes y scripts.
    #[command(subcommand)]
    Token(TokenCmd),
    /// Copia consistente de la base de datos en un archivo nuevo.
    Backup { file: PathBuf },
}

#[derive(Subcommand)]
enum UserCmd {
    /// Crea una cuenta (pide la contraseña; en scripts, la primera línea de stdin).
    Add {
        username: String,
        #[arg(long)]
        name: Option<String>,
    },
    List,
    /// Cambia la contraseña y cierra sus sesiones.
    Passwd { username: String },
}

#[derive(Subcommand)]
enum TokenCmd {
    /// Crea un token y lo muestra una sola vez.
    Add {
        username: String,
        name: String,
        /// Solo lectura (la API solo acepta lecturas y el MCP solo consultas).
        #[arg(long)]
        read_only: bool,
        /// Limitarlo a estos espacios (id; se puede repetir).
        #[arg(long = "space", value_name = "ID")]
        spaces: Vec<i64>,
        /// Caduca a los N días.
        #[arg(long, value_name = "DÍAS")]
        expires_in_days: Option<i64>,
    },
    List { username: Option<String> },
    Revoke { id: i64 },
}

fn read_password(prompt: &str) -> anyhow::Result<String> {
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        eprint!("{prompt} (se verá al escribir): ");
        std::io::stderr().flush()?;
    }
    let mut line = String::new();
    stdin.lock().read_line(&mut line)?;
    let pw = line.trim_end_matches(['\r', '\n']).to_string();
    if pw.is_empty() {
        bail!("contraseña vacía");
    }
    Ok(pw)
}

async fn find_user(db: &Db, username: &str) -> anyhow::Result<elyptia_core::User> {
    db.find_user(username)
        .await?
        .with_context(|| format!("no existe el usuario '{username}'"))
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_writer(std::io::stderr)
        .init();

    let args = Args::parse();
    let path = args.db.clone().unwrap_or_else(Db::default_path);
    let db = Db::open(&path).await?;

    match args.cmd.unwrap_or(Cmd::Serve) {
        Cmd::Serve => {
            let state = AppState::new(db, Options { public_url: args.public_url.clone(), clickup_base: args.clickup_api.clone(), ..Default::default() }).await?;
            let listener = tokio::net::TcpListener::bind((args.host.as_str(), args.port)).await?;
            tracing::info!("Base de datos: {}", path.display());
            tracing::info!("Elyptia en http://{}", listener.local_addr()?);
            if let Some(code) = state.setup_code() {
                tracing::info!("Sin cuentas todavía. Código de configuración: {code}");
                tracing::info!("Ábrelo en el navegador y crea la primera cuenta con ese código.");
            }
            elyptia_server::serve(state, listener).await?;
        }
        Cmd::User(UserCmd::Add { username, name }) => {
            let password = read_password("Contraseña")?;
            let name = name.unwrap_or_else(|| username.clone());
            let u = db.create_user(NewUser { username, name, password }).await?;
            println!("Cuenta creada: {} (id {}){}", u.username, u.id, if u.is_admin { ", administrador" } else { "" });
        }
        Cmd::User(UserCmd::List) => {
            for u in db.list_users().await? {
                println!(
                    "{:>4}  {:<20} {:<24} {}{}",
                    u.id,
                    u.username,
                    u.name,
                    u.created_at,
                    if u.is_admin { "  admin" } else if !u.can_login { "  sin acceso (importada)" } else { "" }
                );
            }
        }
        Cmd::User(UserCmd::Passwd { username }) => {
            let u = find_user(&db, &username).await?;
            let password = read_password("Nueva contraseña")?;
            db.set_password(u.id, &password, None).await?;
            if u.can_login {
                println!("Contraseña cambiada; sesiones de {} cerradas.", u.username);
            } else {
                println!("{} ya puede entrar con esa contraseña.", u.username);
            }
        }
        Cmd::Token(TokenCmd::Add { username, name, read_only, spaces, expires_in_days }) => {
            let u = find_user(&db, &username).await?;
            let t = db
                .create_token(u.id, NewToken {
                    name,
                    read_only,
                    space_ids: (!spaces.is_empty()).then_some(spaces),
                    expires_in_days,
                })
                .await?;
            eprintln!("Token «{}» para {} (guárdalo: no se volverá a mostrar):", t.info.name, u.username);
            println!("{}", t.secret);
        }
        Cmd::Token(TokenCmd::List { username }) => {
            let users = match username {
                Some(name) => vec![find_user(&db, &name).await?],
                None => db.list_users().await?,
            };
            for u in users {
                for t in db.list_tokens(u.id).await? {
                    let mut limits = Vec::new();
                    if t.read_only {
                        limits.push("solo lectura".to_string());
                    }
                    if let Some(s) = &t.space_ids {
                        limits.push(format!("espacios {s:?}"));
                    }
                    if let Some(e) = &t.expires_at {
                        limits.push(format!("caduca {}", &e[..10]));
                    }
                    println!(
                        "{:>4}  {:<12} {:<24} {:<12} usado: {}{}  {}",
                        t.id,
                        u.username,
                        t.name,
                        format!("{}…", t.prefix),
                        t.last_used_at.as_deref().unwrap_or("nunca"),
                        t.last_used_ip.as_deref().map(|ip| format!(" desde {ip}")).unwrap_or_default(),
                        if limits.is_empty() { "acceso completo".into() } else { limits.join(", ") }
                    );
                }
            }
        }
        Cmd::Token(TokenCmd::Revoke { id }) => {
            db.revoke_token_by_id(id).await?;
            println!("Token {id} revocado.");
        }
        Cmd::Backup { file } => {
            db.backup_to(&file).await?;
            println!("Copia guardada en {}", file.display());
        }
    }
    Ok(())
}
