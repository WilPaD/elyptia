//! WebSocket de edición colaborativa (`/api/v1/docs/{id}/ws`) con el protocolo de `y-websocket`:
//! cada mensaje es `varUint(tipo)` + datos.
//! - 0 = sincronización: `varUint(subtipo)` + `varUint8Array(datos)`; subtipo 0 = paso 1 (vector de
//!   estado), 1 = paso 2 (lo que falta), 2 = actualización.
//! - 1 = presencia (cursores y nombres): se reenvía tal cual a los demás.

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt, StreamExt};
use elyptia_core::collab::LiveDoc;
use elyptia_core::{Actor, Db};

const SYNC: u64 = 0;
const AWARENESS: u64 = 1;
const STEP1: u64 = 0;
const STEP2: u64 = 1;
const UPDATE: u64 = 2;

/// Origen de los mensajes de presencia (distinto de las actualizaciones).
const AWARENESS_FLAG: u64 = 1 << 63;

fn write_var(out: &mut Vec<u8>, mut n: u64) {
    while n >= 0x80 {
        out.push((n as u8 & 0x7f) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

fn read_var(data: &[u8], pos: &mut usize) -> Option<u64> {
    let mut n: u64 = 0;
    let mut shift = 0;
    loop {
        let b = *data.get(*pos)?;
        *pos += 1;
        n |= u64::from(b & 0x7f) << shift;
        if b < 0x80 {
            return Some(n);
        }
        shift += 7;
        if shift > 63 {
            return None;
        }
    }
}

fn read_bytes<'a>(data: &'a [u8], pos: &mut usize) -> Option<&'a [u8]> {
    let len = read_var(data, pos)? as usize;
    let out = data.get(*pos..*pos + len)?;
    *pos += len;
    Some(out)
}

/// Mensaje de sincronización ya enmarcado.
pub fn sync_message(kind: u64, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 8);
    write_var(&mut out, SYNC);
    write_var(&mut out, kind);
    write_var(&mut out, payload.len() as u64);
    out.extend_from_slice(payload);
    out
}

/// Una conexión de un editor.
pub async fn session(db: Db, actor: Actor, live: Arc<LiveDoc>, socket: WebSocket) {
    let conn: u64 = rand_id();
    let mut rx = live.tx.subscribe();
    let (mut sink, mut stream) = socket.split();
    // Paso 1: el servidor manda su vector de estado; el cliente responde con lo que falta.
    if sink.send(Message::Binary(sync_message(STEP1, &live.state_vector()).into())).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            msg = stream.next() => {
                let data = match msg {
                    Some(Ok(Message::Binary(b))) => b,
                    Some(Ok(Message::Ping(_) | Message::Pong(_) | Message::Text(_))) => continue,
                    _ => break,
                };
                for reply in handle(&db, &actor, &live, conn, &data) {
                    if sink.send(Message::Binary(reply.into())).await.is_err() {
                        break;
                    }
                }
            }
            got = rx.recv() => match got {
                Ok((origin, bytes)) if origin & !AWARENESS_FLAG != conn => {
                    let framed = if origin & AWARENESS_FLAG != 0 { bytes } else { sync_message(UPDATE, &bytes) };
                    if sink.send(Message::Binary(framed.into())).await.is_err() {
                        break;
                    }
                }
                Ok(_) => {}
                // Se quedó atrás: que se vuelva a sincronizar.
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    let _ = sink.send(Message::Binary(sync_message(STEP1, &live.state_vector()).into())).await;
                }
                Err(_) => break,
            }
        }
    }
    // Al salir, se guarda lo pendiente.
    if let Err(e) = db.persist_live(&live).await {
        tracing::warn!("doc {}: no se pudo guardar: {e}", live.id);
    }
}

/// Procesa un mensaje del cliente; devuelve las respuestas para él.
fn handle(db: &Db, actor: &Actor, live: &LiveDoc, conn: u64, data: &[u8]) -> Vec<Vec<u8>> {
    let mut pos = 0;
    let Some(kind) = read_var(data, &mut pos) else { return Vec::new() };
    match kind {
        SYNC => {
            let Some(sub) = read_var(data, &mut pos) else { return Vec::new() };
            let Some(payload) = read_bytes(data, &mut pos) else { return Vec::new() };
            match sub {
                STEP1 => match live.diff(payload) {
                    Ok(diff) => vec![sync_message(STEP2, &diff)],
                    Err(_) => Vec::new(),
                },
                STEP2 | UPDATE => {
                    // Un token de solo lectura puede ver pero no editar.
                    if !actor.scope.read_only {
                        if let Err(e) = db.apply_doc_update(live, actor, conn, payload) {
                            tracing::warn!("doc {}: cambio rechazado: {e}", live.id);
                        }
                    }
                    Vec::new()
                }
                _ => Vec::new(),
            }
        }
        AWARENESS => {
            let _ = live.tx.send((conn | AWARENESS_FLAG, data.to_vec()));
            Vec::new()
        }
        _ => Vec::new(),
    }
}

fn rand_id() -> u64 {
    let mut b = [0u8; 8];
    let _ = getrandom_fill(&mut b);
    u64::from_le_bytes(b) & !AWARENESS_FLAG
}

fn getrandom_fill(buf: &mut [u8]) -> Result<(), ()> {
    use rand_core::{OsRng, RngCore};
    OsRng.fill_bytes(buf);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enteros_variables_como_lib0() {
        for n in [0u64, 1, 127, 128, 300, 16_384, u32::MAX as u64] {
            let mut out = Vec::new();
            write_var(&mut out, n);
            let mut pos = 0;
            assert_eq!(read_var(&out, &mut pos), Some(n));
            assert_eq!(pos, out.len());
        }
        let mut out = Vec::new();
        write_var(&mut out, 300);
        assert_eq!(out, [0xac, 0x02]);
        let msg = sync_message(UPDATE, &[1, 2, 3]);
        assert_eq!(msg, [0, 2, 3, 1, 2, 3]);
    }
}
