App de escritorio de Elyptia. Elige el archivo de tu sistema: el **instalador**, o la versión
**portable**, que se abre sin instalar nada.

Incluye espacios de trabajo aislados, miembros, roles, permisos concedibles, grupos de usuarios y
paneles de administración del workspace y de cada espacio.

La versión 0.3.0 añade la identidad visual «Observatorio editorial», temas claros y oscuros, la
tipografía Inter, controles propios (selectores, fechas, etiquetas, responsables y tiempo),
edición rápida en listas, tablas, tablero y calendario, vistas móviles más cómodas, captura rápida
sin marco y una app de escritorio con ventana y bandeja propias.

| Sistema | Instalador | Portable (sin instalar) |
|---|---|---|
| **Windows** (64 bits) | `…_x64-setup.exe` o `…_x64_es-ES.msi` | `…_windows_x64_portable.exe` |
| **Mac** con Apple Silicon (M1 o posterior) | `…_aarch64.dmg` | `…_macos_aarch64.app.zip` |
| **Mac** con Intel | `…_x64.dmg` | `…_macos_x64.app.zip` |
| **Linux** (Debian, Ubuntu) | `…_amd64.deb` / `…_arm64.deb` | `…_amd64.AppImage` / `…_aarch64.AppImage` |
| **Linux** (Fedora, openSUSE) | `…x86_64.rpm` / `…aarch64.rpm` | `…_amd64.AppImage` / `…_aarch64.AppImage` |

### Al abrirla por primera vez

Esta versión **no está firmada**, así que el sistema avisa:

- **Windows**: «Windows protegió su PC» → **Más información** → **Ejecutar de todas formas**. La
  versión portable necesita WebView2, que ya viene con Windows 10 y 11.
- **Mac**: si dice que la app «está dañada» o que no se puede comprobar el desarrollador, abre la
  Terminal y ejecuta `xattr -cr /ruta/a/Elyptia.app` (por ejemplo, `xattr -cr /Applications/Elyptia.app`).
- **Linux (AppImage)**: dale permiso de ejecución (`chmod +x Elyptia_*.AppImage`) y ábrelo.

Para comprobar una descarga: `SHA256SUMS.txt` tiene la suma SHA-256 de cada archivo.

¿Solo quieres la web? Con Docker no hace falta instalar nada: ver «Probarlo con Docker» en el
[README](https://github.com/WilPaD/elyptia#probarlo-con-docker).
