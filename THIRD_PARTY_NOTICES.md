# Avisos de terceros

Elyptia se distribuye bajo AGPL-3.0-or-later (ver `LICENSE`). Incluye o enlaza software de
terceros con licencias compatibles. Las principales dependencias directas:

## Interfaz web (`web/`)

| Paquete | Licencia |
|---|---|
| [Vue](https://github.com/vuejs/core) | MIT |
| [Vue Router](https://github.com/vuejs/router) | MIT |
| [Pinia](https://github.com/vuejs/pinia) | MIT |
| [vue-draggable-plus](https://github.com/Alfred-Skyblue/vue-draggable-plus) / [SortableJS](https://github.com/SortableJS/Sortable) | MIT |
| [Lucide](https://github.com/lucide-icons/lucide) (iconos) | ISC; partes derivadas de Feather (MIT) |
| [TipTap](https://github.com/ueberdosis/tiptap) / [ProseMirror](https://github.com/ProseMirror) (editor de docs, colaboración) | MIT |
| [Yjs](https://github.com/yjs/yjs), [y-websocket](https://github.com/yjs/y-websocket) (edición colaborativa) | MIT |

## Servidor y escritorio (Rust)

| Crate | Licencia |
|---|---|
| [axum](https://github.com/tokio-rs/axum), [tokio](https://github.com/tokio-rs/tokio) | MIT |
| [sqlx](https://github.com/launchbadge/sqlx) | MIT o Apache-2.0 |
| [Tauri](https://github.com/tauri-apps/tauri) y sus plugins (notificaciones, atajo global, instancia única) | MIT o Apache-2.0 |
| [ureq](https://github.com/algesten/ureq) (ntfy, Telegram, ClickUp) | MIT o Apache-2.0 |
| [zip](https://github.com/zip-rs/zip2) (exportar docs) | MIT |
| [rust-embed](https://github.com/pyrossh/rust-embed) | MIT |
| [yrs](https://github.com/y-crdt/y-crdt) (Yjs en Rust, edición colaborativa) | MIT |
| [RustCrypto](https://github.com/RustCrypto): p256, hkdf, aes-gcm, sha2, rand_core (push web) | MIT o Apache-2.0 |
| [base64](https://github.com/marshallpierce/rust-base64) | MIT o Apache-2.0 |
| [futures-util](https://github.com/rust-lang/futures-rs) | MIT o Apache-2.0 |
| [serde](https://github.com/serde-rs/serde), [clap](https://github.com/clap-rs/clap), [chrono](https://github.com/chronotope/chrono) | MIT o Apache-2.0 |
| [SQLite](https://sqlite.org) | Dominio público |

La lista completa de dependencias está en `Cargo.lock` y `web/pnpm-lock.yaml`.

Antes de añadir una dependencia, comprueba que su licencia es compatible con AGPL-3.0
(MIT, BSD, ISC, Apache-2.0, MPL-2.0, LGPL, GPL-3.0 y AGPL-3.0 lo son).
