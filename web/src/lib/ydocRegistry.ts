// Registro de las copias de los docs guardadas en este dispositivo (sin cargar Yjs: lo usa la
// capa sin conexión, que va en el paquete principal).
//
// Cada doc se guarda en su propia base de IndexedDB (y-indexeddb) llamada
// `elyptia-ydoc-{id}-{época}`; los docs creados sin conexión, `elyptia-ydoc-{id provisional}-local`.

import { idbGet, idbSet } from './idb'
import { activeWorkspaceId } from './workspaceContext'

const PREFIX = 'elyptia-ydoc-'

export const localDocName = (id: number, epoch: string | null) => `${PREFIX}${id}-${epoch ?? 'local'}`

async function names(): Promise<string[]> {
  return (await idbGet<string[]>('meta', 'ydocs')) ?? []
}

/** Anota una copia (para poder borrarla al cerrar sesión). */
export async function registerDoc(name: string) {
  const all = await names()
  if (!all.includes(name)) await idbSet('meta', 'ydocs', [...all, name])
}

function deleteDb(name: string): Promise<void> {
  return new Promise((resolve) => {
    if (typeof indexedDB === 'undefined') return resolve()
    const req = indexedDB.deleteDatabase(name)
    req.onsuccess = req.onerror = req.onblocked = () => resolve()
  })
}

/** Borra una copia. */
export async function forgetDoc(name: string) {
  await deleteDb(name)
  await idbSet('meta', 'ydocs', (await names()).filter((n) => n !== name))
  const dirty = await dirtyDocs()
  if (name in dirty) {
    delete dirty[name]
    await idbSet('meta', 'ydocDirty', dirty)
  }
}

/** Borra las copias de otras épocas de un doc (historias que ya no son la del servidor). */
export async function forgetOtherEpochs(id: number, keep: string) {
  for (const n of await names()) if (n.startsWith(`${PREFIX}${id}-`) && n !== keep) await forgetDoc(n)
}

/** Copia con cambios hechos sin conexión pendiente de enviar, con su workspace. */
export interface DirtyDoc {
  docId: number
  workspaceId: number | null
}

/** Copias con cambios hechos sin conexión que faltan por enviar: nombre → doc y workspace. */
export async function dirtyDocs(): Promise<Record<string, DirtyDoc>> {
  const raw = (await idbGet<Record<string, unknown>>('meta', 'ydocDirty')) ?? {}
  const out: Record<string, DirtyDoc> = {}
  for (const [name, v] of Object.entries(raw)) {
    if (typeof v === 'number') out[name] = { docId: v, workspaceId: null }
    else if (v && typeof v === 'object' && typeof (v as DirtyDoc).docId === 'number') {
      const d = v as DirtyDoc
      out[name] = { docId: d.docId, workspaceId: d.workspaceId ?? null }
    }
  }
  return out
}

export async function markDirty(name: string, docId: number, workspaceId: number | null = activeWorkspaceId()) {
  const d = await dirtyDocs()
  const cur = d[name]
  if (!cur || cur.docId !== docId || cur.workspaceId !== workspaceId) {
    await idbSet('meta', 'ydocDirty', { ...d, [name]: { docId, workspaceId } })
  }
}

export async function markClean(name: string) {
  const d = await dirtyDocs()
  if (name in d) {
    delete d[name]
    await idbSet('meta', 'ydocDirty', d)
  }
}

/** Borra todas las copias (al cerrar sesión). */
export async function clearLocalDocs() {
  for (const n of await names()) await deleteDb(n)
  await idbSet('meta', 'ydocs', [])
  await idbSet('meta', 'ydocDirty', {})
}

export function toBase64(bytes: Uint8Array): string {
  let s = ''
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000))
  return btoa(s)
}

export function fromBase64(b64: string): Uint8Array {
  const s = atob(b64)
  const out = new Uint8Array(s.length)
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i)
  return out
}
