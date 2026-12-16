// Copias de los docs en el dispositivo (con Yjs): leerlas y enviarlas al servidor sin tener el
// editor abierto. Se carga solo cuando hace falta (import dinámico).

import * as Y from 'yjs'
import { IndexeddbPersistence } from 'y-indexeddb'
import { WebsocketProvider } from 'y-websocket'
import { dirtyDocs, forgetDoc, markClean, markDirty, registerDoc, toBase64 } from './ydocRegistry'
import { activeWorkspaceId } from './workspaceContext'

/** Dirección base del WebSocket de los docs. */
export const docSocketBase = () => `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/api/v1/docs`

/** Ruta del WebSocket de un doc con su workspace (la cabecera no se puede poner en WebSocket). */
export const docSocketPath = (docId: number, workspaceId: number | null = activeWorkspaceId()) =>
  workspaceId === null ? `${docId}/ws` : `${docId}/ws?workspace=${workspaceId}`

/** Estado Yjs completo de una copia (o null si está vacía). */
export async function localDocState(name: string): Promise<Uint8Array | null> {
  const ydoc = new Y.Doc()
  const p = new IndexeddbPersistence(name, ydoc)
  await p.whenSynced
  const state = Y.encodeStateAsUpdate(ydoc)
  const empty = ydoc.store.clients.size === 0
  await p.destroy()
  ydoc.destroy()
  return empty ? null : state
}

export async function localDocStateB64(name: string): Promise<string | null> {
  const s = await localDocState(name)
  return s ? toBase64(s) : null
}

/** Envía una copia al doc del servidor (sincronización de y-websocket) sin abrir el editor. */
async function pushLocalDoc(name: string, docId: number, workspaceId: number | null): Promise<boolean> {
  const ydoc = new Y.Doc()
  const p = new IndexeddbPersistence(name, ydoc)
  await p.whenSynced
  const provider = new WebsocketProvider(docSocketBase(), docSocketPath(docId, workspaceId), ydoc, { disableBc: true })
  const ok = await new Promise<boolean>((resolve) => {
    const timer = setTimeout(() => resolve(false), 15_000)
    provider.on('sync', (synced: boolean) => {
      if (synced) {
        clearTimeout(timer)
        resolve(true)
      }
    })
  })
  // Lo propio sale antes de recibir la respuesta del servidor; un margen para que llegue.
  await new Promise((r) => setTimeout(r, 400))
  provider.destroy()
  await p.destroy()
  ydoc.destroy()
  return ok
}

/** Época actual del doc en el servidor (null si no existe o no hay acceso). */
async function serverEpoch(docId: number, workspaceId: number | null): Promise<string | null | undefined> {
  try {
    const headers: Record<string, string> = { 'X-Requested-With': 'elyptia' }
    if (workspaceId !== null) headers['X-Elyptia-Workspace'] = String(workspaceId)
    const res = await fetch(`/api/v1/docs/${docId}`, { headers })
    if (res.status === 404) return null
    if (!res.ok) return undefined
    return ((await res.json()) as { yepoch?: string }).yepoch ?? undefined
  } catch {
    return undefined
  }
}

/**
 * Envía los docs editados sin conexión. Devuelve avisos de lo que no se pudo unir (el doc se
 * borró, o su historia en el servidor se rehízo: mezclar las dos duplicaría el texto).
 */
export async function pushPendingDocs(): Promise<string[]> {
  const notices: string[] = []
  for (const [name, dirty] of Object.entries(await dirtyDocs())) {
    const docId = dirty.docId
    const workspaceId = dirty.workspaceId ?? activeWorkspaceId()
    if (docId < 0) continue
    const epoch = await serverEpoch(docId, workspaceId)
    if (epoch === undefined) continue // sin conexión: más tarde
    const local = name.slice(name.lastIndexOf('-') + 1)
    if (epoch === null) {
      notices.push('Un doc editado sin conexión ya no existe en el servidor: sus cambios no se pudieron guardar.')
      await forgetDoc(name)
      continue
    }
    // Los docs creados sin conexión («local») son la misma historia que el servidor.
    if (local !== 'local' && local !== epoch) {
      notices.push('Un doc editado sin conexión se restauró en el servidor mientras tanto: se conserva la versión del servidor.')
      await forgetDoc(name)
      continue
    }
    if (await pushLocalDoc(name, docId, workspaceId)) {
      await markClean(name)
      // La copia de un doc creado sin conexión ya no hace falta (el servidor tiene su historia).
      if (local === 'local') await forgetDoc(name)
    }
  }
  return notices
}

/** Tras crear en el servidor un doc escrito sin conexión: hay que enviarle lo escrito después. */
export async function adoptCreatedDoc(tempName: string, realId: number) {
  await registerDoc(tempName)
  await markDirty(tempName, realId)
}
