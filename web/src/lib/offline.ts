// Trabajo sin conexión.
//
// - Cada respuesta de lectura (GET) se guarda en IndexedDB; sin conexión se usa la guardada.
// - Crear, cambiar y borrar tareas y comentar se pueden hacer sin conexión: van a una cola y la
//   interfaz los muestra ya aplicados (syncOverlay). Al volver la conexión se envían en orden, con
//   la hora en que se hicieron: el servidor decide campo a campo (gana el último cambio) y no
//   duplica creaciones al reintentar.
// - Al cerrar sesión se borra todo lo guardado en el dispositivo.

import { reactive } from 'vue'
import { idbClear, idbDelete, idbGet, idbKeys, idbSet } from './idb'
import { overlayTaskDetail, overlayTaskList, remapOp, type OverlayCtx, type PendingOp } from './syncOverlay'
import type { AuthStatus, SpaceTree, TaskDetail, Task } from './types'

export const syncState = reactive({
  /** Hay conexión con el servidor. */
  online: true,
  /** Cambios esperando a enviarse. */
  pending: 0,
  syncing: false,
  /** Avisos de lo que no se pudo aplicar al sincronizar. */
  notices: [] as string[],
  /** Se está mostrando lo guardado en el dispositivo. */
  stale: false,
})

/** Lecturas que no se guardan (cambian a cada momento o son descargas). */
const NO_CACHE = [/^\/rev\b/, /^\/export/, /^\/backup/, /^\/import\//, /^\/push\/key/, /^\/auth\/sessions/]
const MAX_CACHE = 400

let ops: PendingOp[] = []
let ids: Record<number, number> = {}
let loaded: Promise<void> | null = null

function load(): Promise<void> {
  loaded ??= (async () => {
    ops = (await idbGet<PendingOp[]>('meta', 'outbox')) ?? []
    ids = (await idbGet<Record<number, number>>('meta', 'ids')) ?? {}
    syncState.pending = ops.length
  })()
  return loaded
}

async function saveQueue() {
  await idbSet('meta', 'outbox', ops)
  await idbSet('meta', 'ids', ids)
  syncState.pending = ops.length
}

export function isCacheable(path: string): boolean {
  return !NO_CACHE.some((r) => r.test(path))
}

let puts = 0
export async function cachePut(path: string, data: unknown) {
  await idbSet('cache', path, { at: Date.now(), data })
  // De vez en cuando se borran las más antiguas.
  if (++puts % 50 === 0) {
    const keys = await idbKeys('cache')
    if (keys.length > MAX_CACHE) {
      const entries = await Promise.all(keys.map(async (k) => [k, ((await idbGet<{ at: number }>('cache', k))?.at ?? 0)] as const))
      entries.sort((a, b) => a[1] - b[1])
      for (const [k] of entries.slice(0, entries.length - MAX_CACHE)) await idbDelete('cache', k)
    }
  }
}

export async function cacheGet<T>(path: string): Promise<T | undefined> {
  return (await idbGet<{ data: T }>('cache', path))?.data
}

/** Usuario dueño de lo guardado: si entra otro, se borra todo. */
export async function claimFor(userId: number | null) {
  const owner = await idbGet<number | null>('meta', 'owner')
  if (owner !== undefined && owner !== null && owner !== userId && userId !== null) await clearOffline()
  if (userId !== null) await idbSet('meta', 'owner', userId)
}

export async function clearOffline() {
  await idbClear('cache')
  await idbClear('meta')
  ops = []
  ids = {}
  syncState.pending = 0
  syncState.notices = []
}

async function ctx(): Promise<OverlayCtx> {
  const tree = (await cacheGet<SpaceTree[]>('/tree')) ?? null
  const status = await cacheGet<AuthStatus>('/auth/status')
  return { tree, me: status?.user ? { id: status.user.id, username: status.user.username, name: status.user.name } : null }
}

/** Aplica los cambios pendientes a una lectura (guardada o recién llegada). */
export async function withPending<T>(path: string, data: T | null): Promise<T | null> {
  await load()
  if (!ops.length) return data
  const [p, query = ''] = path.split('?')
  const pending = ops.map((o) => remapOp(o, ids))
  if (p === '/tasks' && Array.isArray(data)) return overlayTaskList(query, data as Task[], pending, await ctx()) as T
  const m = /^\/tasks\/(-?\d+)$/.exec(p!)
  if (m) return overlayTaskDetail(Number(m[1]), data as TaskDetail | null, pending, await ctx()) as T | null
  return data
}

/** Id real de una tarea creada sin conexión, si ya se envió. */
export async function realId(id: number): Promise<number> {
  await load()
  return ids[id] ?? id
}

// ---------- Cola ----------

/** ¿Se puede hacer sin conexión? Devuelve la etiqueta para los avisos, o null. */
export function queueable(method: string, path: string, body: unknown): string | null {
  const b = (body ?? {}) as Record<string, unknown>
  if (method === 'POST' && path === '/tasks') return `crear «${String(b.title ?? '')}»`
  if (method === 'PATCH' && /^\/tasks\/-?\d+$/.test(path)) return 'cambiar una tarea'
  if (method === 'DELETE' && /^\/tasks\/-?\d+$/.test(path)) return 'eliminar una tarea'
  if (method === 'POST' && /^\/tasks\/-?\d+\/comments$/.test(path)) return 'comentar'
  return null
}

let tempSeq = 0
/** Guarda un cambio para enviarlo después y devuelve el resultado provisional. */
export async function enqueue(method: PendingOp['method'], path: string, body: Record<string, unknown> | undefined, label: string): Promise<unknown> {
  await load()
  const op: PendingOp = { at: Date.now(), method, path, body, label }
  if (method === 'POST') {
    op.key = crypto.randomUUID?.() ?? `${Date.now()}-${Math.random()}`
    op.temp = -(Date.now() * 10 + (tempSeq++ % 10))
  }
  // Si la tarea se creó sin conexión y luego se borra, basta con no crearla.
  const target = /^\/tasks\/(-\d+)$/.exec(path)
  if (method === 'DELETE' && target) {
    const tid = Number(target[1])
    if (ids[tid] === undefined) {
      ops = ops.filter((o) => o.temp !== tid && !o.path.startsWith(`/tasks/${tid}`) && o.body?.parent_id !== tid)
      await saveQueue()
      return undefined
    }
  }
  ops.push(op)
  await saveQueue()
  if (method === 'DELETE') return undefined
  if (method === 'POST' && path === '/tasks') {
    return (await withPending(`/tasks/${op.temp}`, null)) ?? { id: op.temp }
  }
  if (method === 'POST') {
    const detail = await withPending(path.replace(/\/comments$/, ''), (await cacheGet<TaskDetail>(path.replace(/\/comments$/, ''))) ?? null)
    return detail?.comments[detail.comments.length - 1]
  }
  const cached = (await cacheGet<TaskDetail>(path)) ?? null
  return (await withPending(path, cached)) ?? { id: Number(path.split('/').pop()) }
}

export interface SendResult {
  ok: boolean
  status: number
  json: unknown
  ignored: string | null
}

const FIELD_NAMES: Record<string, string> = {
  title: 'el título',
  description: 'la descripción',
  status: 'el estado',
  priority: 'la prioridad',
  due_date: 'la fecha límite',
  start_date: 'la fecha de inicio',
  tags: 'las etiquetas',
  assignees: 'los responsables',
  list: 'la lista',
}

/**
 * Envía la cola en orden. `send` hace la petición; si lanza (sin conexión) se para y se reintenta
 * más tarde. Devuelve true si se envió algo.
 */
export async function flush(send: (op: PendingOp) => Promise<SendResult>): Promise<boolean> {
  await load()
  if (!ops.length || syncState.syncing) return false
  syncState.syncing = true
  let sent = false
  try {
    while (ops.length) {
      const op = remapOp(ops[0]!, ids)
      let res: SendResult
      try {
        res = await send(op)
      } catch {
        syncState.online = false
        break
      }
      sent = true
      if (res.ok) {
        if (op.temp !== undefined && op.path === '/tasks') {
          const id = (res.json as { id?: number } | null)?.id
          if (typeof id === 'number') ids[op.temp] = id
        }
        if (res.ignored) {
          const fields = res.ignored.split(',').map((f) => FIELD_NAMES[f] ?? f)
          syncState.notices.push(`Al ${op.label}: no se cambió ${fields.join(', ')} porque alguien lo cambió después.`)
        }
      } else {
        const msg = (res.json as { error?: string } | null)?.error ?? `error ${res.status}`
        syncState.notices.push(`No se pudo ${op.label}: ${msg}.`)
      }
      ops.shift()
      await saveQueue()
    }
  } finally {
    syncState.syncing = false
  }
  return sent
}

/** Para los tests. */
export async function _resetForTests() {
  loaded = null
  await clearOffline()
}
