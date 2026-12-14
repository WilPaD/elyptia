//! Copia la interfaz compilada (`web/dist`) a OUT_DIR para incrustarla en el binario.
//! Si aún no se ha compilado, incrusta una página que explica cómo hacerlo.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

const PLACEHOLDER: &str = r#"<!doctype html>
<html lang="es"><head><meta charset="utf-8"><title>Elyptia</title></head>
<body style="font-family:system-ui;max-width:560px;margin:15vh auto;line-height:1.5">
<h1>Falta compilar la interfaz</h1>
<p>Este binario se compiló sin la interfaz web. Ejecuta:</p>
<pre>pnpm -C web install
pnpm -C web build
cargo build --release</pre>
<p>La API sigue disponible en <code>/api/v1</code>.</p>
</body></html>"#;

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let dist = manifest.join("../../web/dist");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("web");

    println!("cargo:rerun-if-changed={}", dist.display());

    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).expect("no se pudo crear OUT_DIR/web");

    if dist.join("index.html").is_file() {
        copy_dir(&dist, &out).expect("no se pudo copiar web/dist");
    } else {
        println!(
            "cargo:warning=web/dist no existe: se incrusta una página provisional. \
             Compila la interfaz con `pnpm -C web install && pnpm -C web build`."
        );
        fs::write(out.join("index.html"), PLACEHOLDER).expect("no se pudo escribir la página provisional");
    }
}
