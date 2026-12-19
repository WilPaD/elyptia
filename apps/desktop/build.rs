fn main() {
    // Permisos de la propia app: las ventanas los usan desde la interfaz (local o servida por
    // el servidor) para el marco personalizado y el menú de escritorio.
    let attributes = tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
        "connect_info",
        "use_local",
        "use_server",
        "resume",
        "move_to_server",
        "desktop_state",
        "desktop_action",
    ]));
    tauri_build::try_build(attributes).expect("no se pudo preparar Tauri");
}
