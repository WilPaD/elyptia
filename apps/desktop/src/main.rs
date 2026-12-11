//! App de escritorio: arranca el servidor de Orbita en un puerto local aleatorio
//! y lo muestra en una ventana nativa. Usa la misma base de datos que el MCP.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use orbita_core::Db;
use tauri::{WebviewUrl, WebviewWindowBuilder};

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let key = orbita_core::auth::random_secret(32);
            let port = tauri::async_runtime::block_on(async {
                let db = Db::open(&Db::default_path()).await?;
                let state = orbita_server::AppState::new(
                    db,
                    orbita_server::Options { local_key: Some(key.clone()) },
                )
                .await?;
                let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
                let port = listener.local_addr()?.port();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = orbita_server::serve(state, listener).await {
                        eprintln!("servidor de Orbita detenido: {e}");
                    }
                });
                Ok::<u16, anyhow::Error>(port)
            })?;

            let url: tauri::Url =
                format!("http://127.0.0.1:{port}/api/v1/auth/local?key={key}&next=/").parse()?;
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
                .title("Orbita")
                .inner_size(1280.0, 820.0)
                .min_inner_size(800.0, 500.0)
                // Necesario para que funcione el arrastrar y soltar HTML5 del tablero.
                .disable_drag_drop_handler()
                .build()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar Orbita");
}
