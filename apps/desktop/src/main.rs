//! App de escritorio de Orbita. Dos modos, como se elige en la primera pantalla:
//!
//! - **En este equipo**: arranca el servidor de Orbita dentro de la app (127.0.0.1, puerto fijo
//!   guardado en los ajustes) y entra sin contraseña con una clave aleatoria de cada arranque.
//! - **Mi servidor**: abre la dirección de tu servidor; entras con tu cuenta.
//!
//! La interfaz siempre la sirve un servidor de Orbita, así que la app y la web son idénticas.
//! Las páginas del servidor no tienen acceso a los comandos de la app (Tauri bloquea la IPC
//! para orígenes remotos); solo la pantalla de conexión integrada los usa.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Mutex;

use orbita_core::Db;
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::{AppHandle, Manager, State, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const MAIN: &str = "main";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    /// "local" | "server"; sin valor se muestra la pantalla de conexión.
    mode: Option<String>,
    server: Option<String>,
    /// Puerto del servidor local: fijo para conservar la sesión y las preferencias del navegador.
    local_port: Option<u16>,
}

#[derive(Default)]
struct AppState {
    settings: Mutex<Settings>,
    /// Puerto y clave del servidor local, una vez arrancado.
    local: Mutex<Option<(u16, String)>>,
}

fn settings_path(app: &AppHandle) -> PathBuf {
    app.path()
        .app_config_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("settings.json")
}

fn load_settings(app: &AppHandle) -> Settings {
    std::fs::read_to_string(settings_path(app))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_settings(app: &AppHandle, s: &Settings) -> Result<(), String> {
    let path = settings_path(app);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

/// Dirección de la pantalla de conexión integrada.
fn connect_url() -> Url {
    #[cfg(windows)]
    let u = "http://tauri.localhost/index.html";
    #[cfg(not(windows))]
    let u = "tauri://localhost/index.html";
    u.parse().expect("url válida")
}

fn main_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    app.get_webview_window(MAIN)
        .ok_or_else(|| "no hay ventana principal".to_string())
}

/// Arranca el servidor local (si no lo estaba) y devuelve la URL de entrada.
async fn start_local(app: &AppHandle) -> Result<Url, String> {
    let state = app.state::<AppState>();
    let existing = state.local.lock().unwrap().clone();
    let (port, key) = match existing {
        Some(pk) => pk,
        None => {
            let key = orbita_core::auth::random_secret(32);
            let saved = state.settings.lock().unwrap().local_port;
            // El puerto guardado, o uno libre si está ocupado (la app volverá a iniciar sesión sola).
            let listener = match saved {
                Some(p) => match tokio::net::TcpListener::bind(("127.0.0.1", p)).await {
                    Ok(l) => l,
                    Err(_) => tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?,
                },
                None => tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?,
            };
            let port = listener.local_addr().map_err(|e| e.to_string())?.port();

            let db = Db::open(&Db::default_path()).await.map_err(|e| e.to_string())?;
            let server = orbita_server::AppState::new(db, orbita_server::Options { local_key: Some(key.clone()), ..Default::default() })
                .await
                .map_err(|e| e.to_string())?;
            tauri::async_runtime::spawn(async move {
                if let Err(e) = orbita_server::serve(server, listener).await {
                    eprintln!("servidor de Orbita detenido: {e}");
                }
            });

            {
                let mut s = state.settings.lock().unwrap();
                if s.local_port != Some(port) {
                    s.local_port = Some(port);
                    let _ = save_settings(app, &s);
                }
            }
            *state.local.lock().unwrap() = Some((port, key.clone()));
            (port, key)
        }
    };
    format!("http://127.0.0.1:{port}/api/v1/auth/local?key={key}&next=/")
        .parse::<Url>()
        .map_err(|e| e.to_string())
}

/// Direcciones a probar: la escrita, o sin esquema primero HTTPS y luego HTTP.
fn candidate_urls(raw: &str) -> Result<Vec<String>, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("Escribe la dirección de tu servidor.".into());
    }
    let has_scheme = raw.starts_with("http://") || raw.starts_with("https://");
    if !has_scheme && (raw.starts_with("http:") || raw.starts_with("https:")) {
        return Err("La dirección no es válida.".into());
    }
    let url = raw.trim_end_matches('/');
    if has_scheme && !url.contains("://") {
        return Err("La dirección no es válida.".into());
    }
    let candidates = if has_scheme {
        vec![url.to_string()]
    } else if url.contains("://") {
        return Err("Usa una dirección http:// o https://.".into());
    } else {
        vec![format!("https://{url}"), format!("http://{url}")]
    };
    for c in &candidates {
        let parsed: Url = c.parse().map_err(|_| "La dirección no es válida.".to_string())?;
        if parsed.host_str().is_none_or(str::is_empty) {
            return Err("La dirección no es válida.".into());
        }
    }
    Ok(candidates)
}

/// Comprueba que la dirección es un servidor de Orbita y devuelve la que respondió.
fn check_server(raw: &str) -> Result<String, String> {
    let mut last_error = String::new();
    for url in candidate_urls(raw)? {
        let health = format!("{url}/api/v1/health");
        let response = ureq::get(&health)
            .config()
            .timeout_global(Some(std::time::Duration::from_secs(8)))
            .build()
            .call();
        let body = match response {
            Ok(mut r) => r.body_mut().read_to_string().unwrap_or_default(),
            Err(e) => {
                last_error = format!("No se pudo conectar con {url}: {e}");
                continue;
            }
        };
        let ok = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| v.get("ok").and_then(|b| b.as_bool()))
            .unwrap_or(false);
        return if ok {
            Ok(url)
        } else {
            Err(format!("{url} responde, pero no es un servidor de Orbita."))
        };
    }
    Err(last_error)
}

// ---------- Comandos de la pantalla de conexión ----------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConnectInfo {
    mode: Option<String>,
    server: Option<String>,
    version: &'static str,
    data_path: String,
}

#[tauri::command]
fn connect_info(state: State<'_, AppState>) -> ConnectInfo {
    let s = state.settings.lock().unwrap().clone();
    ConnectInfo {
        mode: s.mode,
        server: s.server,
        version: env!("CARGO_PKG_VERSION"),
        data_path: Db::default_path().display().to_string(),
    }
}

#[tauri::command]
async fn use_local(app: AppHandle) -> Result<(), String> {
    let url = start_local(&app).await?;
    {
        let state = app.state::<AppState>();
        let mut s = state.settings.lock().unwrap();
        s.mode = Some("local".into());
        save_settings(&app, &s)?;
    }
    main_window(&app)?.navigate(url).map_err(|e| e.to_string())
}

#[tauri::command]
async fn use_server(app: AppHandle, url: String) -> Result<(), String> {
    let url = tauri::async_runtime::spawn_blocking(move || check_server(&url))
        .await
        .map_err(|e| e.to_string())??;
    {
        let state = app.state::<AppState>();
        let mut s = state.settings.lock().unwrap();
        s.mode = Some("server".into());
        s.server = Some(url.clone());
        save_settings(&app, &s)?;
    }
    main_window(&app)?
        .navigate(url.parse::<Url>().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

/// Vuelve a lo elegido sin cambiar nada (botón "Cancelar" de la pantalla de conexión).
#[tauri::command]
async fn resume(app: AppHandle) -> Result<(), String> {
    let url = initial_url(&app).await;
    main_window(&app)?.navigate(url).map_err(|e| e.to_string())
}

/// Qué abrir al arrancar según los ajustes guardados.
async fn initial_url(app: &AppHandle) -> Url {
    let s = app.state::<AppState>().settings.lock().unwrap().clone();
    match s.mode.as_deref() {
        Some("local") => start_local(app).await.unwrap_or_else(|e| {
            eprintln!("no se pudo iniciar el servidor local: {e}");
            connect_url()
        }),
        Some("server") => s
            .server
            .and_then(|u| u.parse().ok())
            .unwrap_or_else(connect_url),
        _ => connect_url(),
    }
}

fn build_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let change = MenuItem::with_id(app, "change-server", "Cambiar de servidor…", true, None::<&str>)?;
    let reload = MenuItem::with_id(app, "reload", "Recargar", true, Some("CmdOrCtrl+R"))?;
    let quit = PredefinedMenuItem::quit(app, Some("Salir"))?;
    let sep = PredefinedMenuItem::separator(app)?;
    let orbita = Submenu::with_items(app, "Orbita", true, &[&change, &reload, &sep, &quit])?;
    let edit = Submenu::with_items(
        app,
        "Editar",
        true,
        &[
            &PredefinedMenuItem::undo(app, Some("Deshacer"))?,
            &PredefinedMenuItem::redo(app, Some("Rehacer"))?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, Some("Cortar"))?,
            &PredefinedMenuItem::copy(app, Some("Copiar"))?,
            &PredefinedMenuItem::paste(app, Some("Pegar"))?,
            &PredefinedMenuItem::select_all(app, Some("Seleccionar todo"))?,
        ],
    )?;
    Menu::with_items(app, &[&orbita, &edit])
}

fn main() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![connect_info, use_local, use_server, resume])
        .setup(|app| {
            let handle = app.handle().clone();
            *app.state::<AppState>().settings.lock().unwrap() = load_settings(&handle);

            let url = tauri::async_runtime::block_on(initial_url(&handle));
            let webview_url = if url == connect_url() {
                WebviewUrl::App("index.html".into())
            } else {
                WebviewUrl::External(url)
            };
            WebviewWindowBuilder::new(app, MAIN, webview_url)
                .title("Orbita")
                .inner_size(1280.0, 820.0)
                .min_inner_size(800.0, 500.0)
                // El arrastre del tablero lo maneja la página, no el sistema.
                .disable_drag_drop_handler()
                .build()?;

            app.set_menu(build_menu(&handle)?)?;
            app.on_menu_event(|app, event| {
                let Some(window) = app.get_webview_window(MAIN) else { return };
                match event.id().as_ref() {
                    "change-server" => {
                        let _ = window.navigate(connect_url());
                    }
                    "reload" => {
                        let _ = window.reload();
                    }
                    _ => {}
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar Orbita");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direcciones_candidatas() {
        assert_eq!(candidate_urls("https://orbita.example.org/").unwrap(), vec!["https://orbita.example.org"]);
        assert_eq!(
            candidate_urls(" 192.168.1.10:3000 ").unwrap(),
            vec!["https://192.168.1.10:3000", "http://192.168.1.10:3000"]
        );
        assert!(candidate_urls("").is_err());
        assert!(candidate_urls("ftp://x").is_err());
        assert!(candidate_urls("https://").is_err());
    }

    #[test]
    fn servidor_que_no_responde() {
        // Puerto 9 (discard): nadie escucha
        let err = check_server("http://127.0.0.1:9").unwrap_err();
        assert!(err.contains("No se pudo conectar"), "{err}");
    }
}
