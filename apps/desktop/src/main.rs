//! App de escritorio de Elyptia. Dos modos, como se elige en la primera pantalla:
//!
//! - **En este equipo**: arranca el servidor de Elyptia dentro de la app (127.0.0.1, puerto fijo
//!   guardado en los ajustes) y entra sin contraseña con una clave aleatoria de cada arranque.
//! - **Mi servidor**: abre la dirección de tu servidor; entras con tu cuenta.
//!
//! La interfaz siempre la sirve un servidor de Elyptia, así que la app y la web son idénticas.
//!
//! Extras del escritorio:
//! - **Captura rápida**: Ctrl+Shift+Espacio (donde el sistema permite atajos globales: X11,
//!   Windows, macOS) o `elyptia-desktop --capture`, que se puede asignar a un atajo del
//!   escritorio (GNOME en Wayland). Si la app ya está abierta, la segunda instancia solo le pasa
//!   la orden.
//! - **Icono en la bandeja** con abrir, captura rápida y salir; claro u oscuro según el panel.
//! - **Sigue en segundo plano al cerrar la ventana** (los recordatorios siguen llegando); se vuelve
//!   a abrir desde la bandeja o abriendo Elyptia otra vez (aunque el escritorio no tenga bandeja).
//! - **Notificaciones del sistema** para los recordatorios (modo "en este equipo").
//!
//! Las páginas del servidor no tienen acceso a los comandos de la app (Tauri bloquea la IPC
//! para orígenes remotos); solo la pantalla de conexión integrada los usa.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use elyptia_core::Db;
use serde::{Deserialize, Serialize};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, State, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_notification::NotificationExt;

const MAIN: &str = "main";
const CAPTURE: &str = "capture";
/// Argumento para abrir la captura rápida (también en una instancia que ya está en marcha).
const CAPTURE_ARG: &str = "--capture";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    /// "local" | "server"; sin valor se muestra la pantalla de conexión.
    mode: Option<String>,
    server: Option<String>,
    /// Puerto del servidor local: fijo para conservar la sesión y las preferencias del navegador.
    local_port: Option<u16>,
    /// Al cerrar la ventana: seguir en segundo plano (por defecto) o salir.
    #[serde(default)]
    quit_on_close: bool,
    /// Ya se avisó de que sigue en segundo plano.
    #[serde(default)]
    close_hint_shown: bool,
    /// Icono de la bandeja: "auto" (por defecto), "light" (blanco) o "dark" (negro).
    tray_icon: Option<String>,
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
            let key = elyptia_core::auth::random_secret(32);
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
            // Recordatorios → notificación del sistema.
            let notifier = app.clone();
            let on_reminder: elyptia_server::ReminderHook = Arc::new(move |r: &elyptia_core::Reminder| {
                let body = if r.note.is_empty() { "Recordatorio de Elyptia".to_string() } else { r.note.clone() };
                if let Err(e) = notifier.notification().builder().title(&r.task_title).body(body).show() {
                    eprintln!("no se pudo mostrar la notificación: {e}");
                }
            });
            let server = elyptia_server::AppState::new(
                db,
                elyptia_server::Options { local_key: Some(key.clone()), on_reminder: Some(on_reminder), ..Default::default() },
            )
            .await
            .map_err(|e| e.to_string())?;
            tauri::async_runtime::spawn(async move {
                if let Err(e) = elyptia_server::serve(server, listener).await {
                    eprintln!("servidor de Elyptia detenido: {e}");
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

/// Comprueba que la dirección es un servidor de Elyptia y devuelve la que respondió.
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
            Err(format!("{url} responde, pero no es un servidor de Elyptia."))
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

/// Copia todos los datos de este equipo a un servidor (como espacios nuevos) con un token de la
/// cuenta de destino. Los datos de este equipo no se tocan. Devuelve el informe de la importación.
#[tauri::command]
async fn move_to_server(url: String, token: String) -> Result<serde_json::Value, String> {
    let token = token.trim().to_string();
    if !elyptia_core::auth::looks_like_token(&token) {
        return Err("Pega un token de Elyptia (empieza por «ely_»). Créalo en el servidor: Ajustes › Agentes.".into());
    }
    let url = tauri::async_runtime::spawn_blocking(move || check_server(&url)).await.map_err(|e| e.to_string())??;
    // Exportación completa de la base de este equipo, como su usuario.
    let db = Db::open(&Db::default_path()).await.map_err(|e| e.to_string())?;
    let system = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "yo".into());
    let user = db.ensure_local_user(&system).await.map_err(|e| e.to_string())?;
    let export = db.export_json(&elyptia_core::Actor::user(user.id), None).await.map_err(|e| e.to_string())?;
    let report = tauri::async_runtime::spawn_blocking(move || -> Result<serde_json::Value, String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(600)))
            .http_status_as_error(false)
            .build()
            .into();
        let mut res = agent
            .post(&format!("{url}/api/v1/import"))
            .header("Authorization", &format!("Bearer {token}"))
            .send_json(&export)
            .map_err(|e| format!("No se pudo enviar a {url}: {e}"))?;
        let status = res.status().as_u16();
        let body: serde_json::Value = res.body_mut().read_json().unwrap_or_default();
        match status {
            200 => Ok(serde_json::json!({ "server": url, "report": body })),
            401 => Err("El servidor no acepta ese token (¿revocado o caducado?).".into()),
            403 => Err(format!("El token no puede importar: {}", body["error"].as_str().unwrap_or("usa un token sin límites"))),
            _ => Err(format!("El servidor respondió {status}: {}", body["error"].as_str().unwrap_or("error desconocido"))),
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(report)
}

/// Estado de los ajustes que muestra el menú de escritorio de la interfaz.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopState {
    quit_on_close: bool,
    tray_icon: String,
    mode: Option<String>,
}

#[tauri::command]
fn desktop_state(state: State<'_, AppState>) -> DesktopState {
    let s = state.settings.lock().unwrap().clone();
    DesktopState {
        quit_on_close: s.quit_on_close,
        tray_icon: s.tray_icon.unwrap_or_else(|| "auto".into()),
        mode: s.mode,
    }
}

/// Rehace el menú nativo si existe (macOS); en Linux y Windows el menú vive dentro de la interfaz.
fn sync_native_menu(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    if let Ok(m) = build_menu(app) {
        let _ = app.set_menu(m);
    }
    #[cfg(not(target_os = "macos"))]
    let _ = app;
}

/// Acciones del menú de escritorio de la interfaz. Solo controla ventana, ajustes de la app y
/// navegación interna; no ejecuta comandos del sistema ni toca archivos.
#[tauri::command]
fn desktop_action(app: AppHandle, action: String, value: Option<String>) -> Result<(), String> {
    match action.as_str() {
        "capture" => open_capture(&app),
        "change-server" => {
            main_window(&app)?.navigate(connect_url()).map_err(|e| e.to_string())?;
        }
        "move-data" => {
            let mut url = connect_url();
            url.set_fragment(Some("mover"));
            main_window(&app)?.navigate(url).map_err(|e| e.to_string())?;
        }
        "reload" => main_window(&app)?.reload().map_err(|e| e.to_string())?,
        "quit" => app.exit(0),
        "set-quit-on-close" => {
            let quit = match value.as_deref() {
                Some("true") => true,
                Some("false") => false,
                _ => return Err("valor no válido para seguir en segundo plano".into()),
            };
            update_settings(&app, |s| s.quit_on_close = quit);
            sync_native_menu(&app);
        }
        "set-tray-icon" => {
            let choice = value.unwrap_or_else(|| "auto".into());
            if !matches!(choice.as_str(), "auto" | "light" | "dark") {
                return Err("icono de bandeja no válido".into());
            }
            update_settings(&app, |s| s.tray_icon = (choice != "auto").then_some(choice));
            refresh_tray_icon(&app);
            sync_native_menu(&app);
        }
        other => return Err(format!("acción de escritorio desconocida: {other}")),
    }
    Ok(())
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

/// Dirección de la captura rápida según el modo; `None` si aún no se eligió servidor.
async fn capture_url(app: &AppHandle) -> Option<Url> {
    let s = app.state::<AppState>().settings.lock().unwrap().clone();
    let raw = match s.mode.as_deref() {
        // Entrando con la clave local la ventana tiene sesión aunque sea la primera.
        Some("local") => {
            let login = start_local(app).await.ok()?;
            let mut u = login;
            let key = u.query_pairs().find(|(k, _)| k == "key").map(|(_, v)| v.into_owned())?;
            u.set_query(Some(&format!("key={key}&next=/capture")));
            return Some(u);
        }
        Some("server") => format!("{}/capture", s.server?.trim_end_matches('/')),
        _ => return None,
    };
    raw.parse().ok()
}

/// Muestra la ventana principal (desde la bandeja o al relanzar la app).
fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Abre (o vuelve a mostrar) la ventana pequeña de captura rápida.
fn open_capture(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let Some(url) = capture_url(&app).await else {
            show_main(&app);
            return;
        };
        if let Some(w) = app.get_webview_window(CAPTURE) {
            // Se recarga para empezar en blanco.
            let _ = w.navigate(url);
            let _ = w.show();
            let _ = w.set_focus();
            return;
        }
        let hider = app.clone();
        let built = WebviewWindowBuilder::new(&app, CAPTURE, WebviewUrl::External(url))
            .title("Captura rápida · Elyptia")
            .inner_size(620.0, 136.0)
            // Sin marco del sistema: la interfaz dibuja su propia cabecera, bordes y esquinas.
            .transparent(true)
            .decorations(false)
            .maximizable(false)
            .resizable(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .center()
            .focused(true)
            // La página va a /capture/done al crear la tarea o con Esc: se oculta la ventana.
            .on_navigation(move |u| {
                if u.path() == "/capture/done" {
                    let h = hider.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Some(w) = h.get_webview_window(CAPTURE) {
                            let _ = w.hide();
                        }
                    });
                    return false;
                }
                true
            })
            .build();
        if let Err(e) = built {
            eprintln!("no se pudo abrir la captura rápida: {e}");
        }
    });
}

/// Una llamada D-Bus de la sesión con `gdbus` (viene con GLib); su salida, o nada.
#[cfg(target_os = "linux")]
fn gdbus(args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("gdbus").arg("call").arg("--session").args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// ¿Hay quien muestre iconos de bandeja (KDE, GNOME con AppIndicator, XFCE…)?
fn tray_host_available() -> bool {
    #[cfg(target_os = "linux")]
    {
        gdbus(&[
            "--dest", "org.freedesktop.DBus", "--object-path", "/org/freedesktop/DBus",
            "--method", "org.freedesktop.DBus.NameHasOwner", "org.kde.StatusNotifierWatcher",
        ])
        .is_some_and(|o| o.contains("true"))
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

/// ¿El panel es claro? En GNOME la barra superior es siempre oscura; en el resto se sigue el
/// tema del sistema (portal de freedesktop: 1 = oscuro, 2 = claro).
#[cfg(target_os = "linux")]
fn panel_is_light() -> bool {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    if desktop.contains("gnome") {
        return false;
    }
    gdbus(&[
        "--dest", "org.freedesktop.portal.Desktop", "--object-path", "/org/freedesktop/portal/desktop",
        "--method", "org.freedesktop.portal.Settings.Read", "org.freedesktop.appearance", "color-scheme",
    ])
    .is_some_and(|o| o.contains("uint32 2"))
}

/// Icono simbólico de la bandeja: una sola tinta, como los iconos del sistema (ver assets/tray-*.svg).
/// - Linux: blanco en paneles oscuros (GNOME y la mayoría), negro en paneles claros; o el elegido.
/// - macOS: negro como «plantilla»; el sistema lo recolorea según la barra.
/// - Windows: el logo a color (los iconos de su bandeja suelen serlo).
fn tray_icon(choice: Option<&str>) -> Option<tauri::image::Image<'static>> {
    #[cfg(target_os = "linux")]
    let bytes: Option<&[u8]> = {
        let dark = match choice {
            Some("dark") => true,
            Some("light") => false,
            _ => panel_is_light(),
        };
        Some(if dark { include_bytes!("../icons/tray-dark.png") } else { include_bytes!("../icons/tray-light.png") })
    };
    #[cfg(target_os = "macos")]
    let bytes: Option<&[u8]> = {
        let _ = choice;
        Some(include_bytes!("../icons/tray-dark.png"))
    };
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let bytes: Option<&[u8]> = {
        let _ = choice;
        None
    };
    bytes.and_then(|b| tauri::image::Image::from_bytes(b).ok())
}

/// Vuelve a poner el icono de la bandeja (tras cambiar la opción o el tema del sistema).
fn refresh_tray_icon(app: &AppHandle) {
    let choice = { app.state::<AppState>().settings.lock().unwrap().tray_icon.clone() };
    if let (Some(tray), Some(icon)) = (app.tray_by_id("elyptia"), tray_icon(choice.as_deref())) {
        let _ = tray.set_icon(Some(icon));
    }
}

/// Cambia un ajuste del escritorio y lo guarda.
fn update_settings(app: &AppHandle, f: impl FnOnce(&mut Settings)) {
    let state = app.state::<AppState>();
    let mut s = state.settings.lock().unwrap();
    f(&mut s);
    if let Err(e) = save_settings(app, &s) {
        eprintln!("no se pudieron guardar los ajustes: {e}");
    }
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "tray-open", "Abrir Elyptia", true, None::<&str>)?;
    let capture = MenuItem::with_id(app, "tray-capture", "Captura rápida", true, Some("Ctrl+Shift+Space"))?;
    let quit = MenuItem::with_id(app, "tray-quit", "Salir", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &capture, &PredefinedMenuItem::separator(app)?, &quit])?;
    let mut tray = TrayIconBuilder::with_id("elyptia")
        .tooltip("Elyptia")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "tray-open" => show_main(app),
            "tray-capture" => open_capture(app),
            "tray-quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    let choice = app.state::<AppState>().settings.lock().unwrap().tray_icon.clone();
    tray = match tray_icon(choice.as_deref()) {
        Some(icon) if cfg!(target_os = "macos") => tray.icon_templated(icon),
        Some(icon) => tray.icon(icon),
        None => match app.default_window_icon() {
            Some(icon) => tray.icon(icon.clone()),
            None => tray,
        },
    };
    tray.build(app)?;
    Ok(())
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn build_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let (background, tray_choice) = {
        let s = app.state::<AppState>().settings.lock().unwrap().clone();
        (!s.quit_on_close, s.tray_icon.unwrap_or_else(|| "auto".into()))
    };
    let keep = CheckMenuItem::with_id(app, "keep-running", "Seguir en segundo plano al cerrar", true, background, None::<&str>)?;
    let icon = Submenu::with_items(
        app,
        "Icono de la bandeja",
        true,
        &[
            &CheckMenuItem::with_id(app, "tray-auto", "Automático (según el panel)", true, tray_choice == "auto", None::<&str>)?,
            &CheckMenuItem::with_id(app, "tray-light", "Claro (paneles oscuros)", true, tray_choice == "light", None::<&str>)?,
            &CheckMenuItem::with_id(app, "tray-dark", "Oscuro (paneles claros)", true, tray_choice == "dark", None::<&str>)?,
        ],
    )?;
    let change = MenuItem::with_id(app, "change-server", "Cambiar de servidor…", true, None::<&str>)?;
    let capture = MenuItem::with_id(app, "capture", "Captura rápida", true, None::<&str>)?;
    let move_data = MenuItem::with_id(app, "move-data", "Mover mis datos a un servidor…", true, None::<&str>)?;
    let reload = MenuItem::with_id(app, "reload", "Recargar", true, Some("CmdOrCtrl+R"))?;
    let quit = PredefinedMenuItem::quit(app, Some("Salir"))?;
    let sep = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let elyptia = Submenu::with_items(app, "Elyptia", true, &[&capture, &change, &move_data, &reload, &sep, &keep, &icon, &sep2, &quit])?;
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
    Menu::with_items(app, &[&elyptia, &edit])
}

/// Cuando el proyecto se llamaba «Orbita», la app usaba el identificador `app.orbita.desktop`: sus
/// ajustes y los datos de la ventana (preferencias, cola sin conexión, copias de los docs) se
/// mueven a las carpetas del identificador actual. Debe hacerse antes de abrir ninguna ventana.
fn migrate_legacy_app_dirs(identifier: &str) {
    for base in [dirs::config_dir(), dirs::data_dir(), dirs::cache_dir()].into_iter().flatten() {
        let (old, new) = (base.join("app.orbita.desktop"), base.join(identifier));
        if let Err(e) = elyptia_core::migrate_legacy_dir(&old, &new) {
            eprintln!("no se pudo mover {} a {}: {e}", old.display(), new.display());
        }
    }
}

fn main() {
    let capture_on_start = std::env::args().any(|a| a == CAPTURE_ARG);
    let context = tauri::generate_context!();
    migrate_legacy_app_dirs(&context.config().identifier);
    tauri::Builder::default()
        // Debe ir primero: si ya hay una instancia, esta le pasa los argumentos y termina.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == CAPTURE_ARG) {
                open_capture(app);
            } else {
                show_main(app);
            }
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        open_capture(app);
                    }
                })
                .build(),
        )
        .manage(AppState::default())
        // Cerrar la ventana principal la oculta (sigue en segundo plano), salvo que se elija salir.
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } if window.label() == MAIN => {
                let app = window.app_handle();
                let (quit, hint_shown) = {
                    let state = app.state::<AppState>();
                    let s = state.settings.lock().unwrap();
                    (s.quit_on_close, s.close_hint_shown)
                };
                if quit {
                    return;
                }
                api.prevent_close();
                let _ = window.hide();
                if !hint_shown {
                    update_settings(app, |s| s.close_hint_shown = true);
                    let how = if tray_host_available() { "desde el icono de la bandeja" } else { "abriendo Elyptia otra vez desde las aplicaciones" };
                    let _ = app
                        .notification()
                        .builder()
                        .title("Elyptia sigue en segundo plano")
                        .body(format!("Los recordatorios seguirán llegando. Vuelve {how}. Para salir: menú Elyptia › Salir (o desactiva «Seguir en segundo plano al cerrar»)."))
                        .show();
                }
            }
            // El tema del sistema cambió: el icono de la bandeja quizá también.
            WindowEvent::ThemeChanged(_) => refresh_tray_icon(window.app_handle()),
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            connect_info,
            use_local,
            use_server,
            resume,
            move_to_server,
            desktop_state,
            desktop_action
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            *app.state::<AppState>().settings.lock().unwrap() = load_settings(&handle);

            let url = tauri::async_runtime::block_on(initial_url(&handle));
            let webview_url = if url == connect_url() {
                WebviewUrl::App("index.html".into())
            } else {
                WebviewUrl::External(url)
            };
            WebviewWindowBuilder::new(app, MAIN, webview_url)
                .title("Elyptia")
                .inner_size(1280.0, 820.0)
                .min_inner_size(800.0, 500.0)
                // Sin marco del sistema: la interfaz dibuja sus propios controles, bordes y esquinas.
                .transparent(true)
                .decorations(false)
                // El arrastre del tablero lo maneja la página, no el sistema.
                .disable_drag_drop_handler()
                .build()?;

            // En macOS el menú va en la barra global del sistema; en Linux y Windows la interfaz
            // dibuja su propio menú para que no aparezca ninguna barra de aplicación.
            #[cfg(target_os = "macos")]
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
                    "capture" => open_capture(app),
                    "move-data" => {
                        let mut url = connect_url();
                        url.set_fragment(Some("mover"));
                        let _ = window.navigate(url);
                    }
                    "keep-running" => {
                        update_settings(app, |s| s.quit_on_close = !s.quit_on_close);
                        sync_native_menu(app);
                    }
                    id @ ("tray-auto" | "tray-light" | "tray-dark") => {
                        let choice = id.trim_start_matches("tray-").to_string();
                        update_settings(app, |s| s.tray_icon = (choice != "auto").then_some(choice));
                        refresh_tray_icon(app);
                        // Las casillas del submenú actúan como opciones: se rehace el menú.
                        sync_native_menu(app);
                    }
                    _ => {}
                }
            });

            if let Err(e) = build_tray(&handle) {
                eprintln!("sin icono en la bandeja: {e}");
            }
            // En Wayland los atajos globales no están permitidos: queda `elyptia-desktop --capture`.
            let shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space);
            if let Err(e) = handle.global_shortcut().register(shortcut) {
                eprintln!("atajo global no disponible ({e}); usa `elyptia-desktop {CAPTURE_ARG}` en un atajo del sistema");
            }
            if capture_on_start {
                open_capture(&handle);
            }
            Ok(())
        })
        .run(context)
        .expect("no se pudo iniciar Elyptia");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direcciones_candidatas() {
        assert_eq!(candidate_urls("https://elyptia.example.org/").unwrap(), vec!["https://elyptia.example.org"]);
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
