# Pruebas de extremo a extremo (Chrome)

Prueban la app de verdad: un servidor de Elyptia compilado, la interfaz en Chrome sin cabeza
(controlado por el protocolo de depuración, sin dependencias) y, en algunas, la API de ClickUp
falsa. Complementan los tests de Rust (`cargo test --workspace`) y de la web (`pnpm -C web test`).

```sh
pnpm -C web build && cargo build --release -p elyptia-server
web/e2e/run.sh                    # todas (menos «push»)
web/e2e/run.sh equipo paneles     # solo algunas
```

Necesitan `node`, `google-chrome`, `python3` y `fuser`. Cada prueba arranca un servidor nuevo en
el puerto **3941** con sus datos en una carpeta temporal (usuario `wilbert`, contraseña
`contraseña-segura`, y un token para agentes): **nunca usan tu base**. Al terminar se indica la
carpeta con los registros y las capturas de pantalla.

| Prueba | Qué cubre |
|---|---|
| `importar-exportar` | Exportar, vista previa e importación de JSON, CSV y ClickUp (API falsa) |
| `pwa` | Manifiesto, instalable y que la app abre sin servidor (service worker) |
| `push` | Notificaciones push con el servicio real de Chrome (necesita Internet; no va en «todas») |
| `sin-conexion` | Tareas y comentarios sin conexión, recarga sin red, último cambio por campo, idempotencia |
| `sin-conexion-todo` | Espacio, lista, tarea y docs creados sin conexión, doc existente editado, sincronización |
| `tokens` | Tokens con alcance: solo lectura, espacios y caducidad |
| `docs-en-vivo` | Docs colaborativos con dos navegadores y un agente; también sin conexión |
| `tareas-y-vistas` | Calendario semanal, arrastrar listas, repetición con copia, campos de una lista |
| `docs-anidados` | Subpáginas, docs en listas, ruta y borrado en cascada |
| `automatizaciones` | Programadas, por fecha límite y recordatorios relativos |
| `paneles` | Widgets configurables |
| `equipo` | Reclamar una cuenta importada, invitación por enlace y roles (tres navegadores) |
| `workspaces` | Selector de workspace, crear/cambiar, ajustes del workspace (grupos y permisos) y del espacio |
| `nombre-anterior` | Lo guardado en el navegador con el nombre «Orbita» (preferencias, cola sin conexión, copias de docs) pasa al actual |

Cada script también se puede ejecutar solo: `node web/e2e/equipo.mjs <servidor> <carpeta> <token>`
(con un servidor ya en marcha, p. ej. el de `seed.sh`).
