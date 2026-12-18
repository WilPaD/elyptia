// Trabajo sin conexión.
//
// - Cada respuesta de lectura (GET) se guarda en IndexedDB; sin conexión se usa la guardada.
// - Casi todo se puede hacer sin conexión (crear espacios, listas, tareas, docs, sprints…; cambiar
//   y borrar): va a una cola y la interfaz lo muestra ya aplicado (syncOverlay). Lo creado lleva un
//   id provisional (negativo) que los cambios siguientes pueden usar. Al volver la conexión se
//   envía en orden, con la hora en que se hizo: en las tareas el servidor decide campo a campo
//   (gana el último cambio), y ninguna creación se duplica al reintentar.
// - Solo necesitan conexión la cuenta (sesiones, contraseña, tokens), importar y exportar y las
//   notificaciones push.
// - Al cerrar sesión se borra todo lo guardado en el dispositivo.

import { reactive } from 'vue'
import { idbClear, idbDelete, idbGet, idbKeys, idbSet } from './idb'
import { clearLocalDocs } from './ydocRegistry'
import {
  hasTempRef,
  overlayCollection,
  overlayDetail,
  overlayTaskDetail,
  overlayTaskList,
  overlayTimer,
  overlayTree,
  provisional,
  remapOp,
  remapPath,
  type OverlayCtx,
  type PendingOp,
} from './syncOverlay'
import type { AuthStatus, SpaceTree, TaskDetail, Task, TimeEntry } from './types'
import { activeWorkspaceId, setActiveWorkspaceId } from './workspaceContext'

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

/** Claves globales del usuario (no dependen del workspace seleccionado). */
const GLOBAL_CACHE = /^(\/auth\/|\/workspaces$|\/settings$)/

/** Clave en IndexedDB: separada por workspace salvo las lecturas globales del usuario. */
function cacheKey(path: string): string {
  const ws = activeWorkspaceId()
  if (ws === null || GLOBAL_CACHE.test(path)) return path
  return `ws:${ws}:${path}`
}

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
  await idbSet('cache', cacheKey(path), { at: Date.now(), data })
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
  return (await idbGet<{ data: T }>('cache', cacheKey(path)))?.data
}

/** Usuario dueño de lo guardado: si entra otro, se borra todo. */
export async function claimFor(userId: number | null) {
  const owner = await idbGet<number | null>('meta', 'owner')
  if (owner !== undefined && owner !== null && owner !== userId && userId !== null) await clearOffline()
  if (userId !== null) await idbSet('meta', 'owner', userId)
}

export async function clearOffline() {
  await clearLocalDocs()
  await idbClear('cache')
  await idbClear('meta')
  ops = []
  ids = {}
  syncState.pending = 0
  syncState.notices = []
}

async function ctx(pending: PendingOp[]): Promise<OverlayCtx> {
  const status = await cacheGet<AuthStatus>('/auth/status')
  const me = status?.user ? { id: status.user.id, username: status.user.username, name: status.user.name } : null
  const cached = (await cacheGet<SpaceTree[]>('/tree')) ?? null
  // El árbol con lo pendiente: así una tarea en una lista nueva sabe sus estados.
  return { tree: cached ? overlayTree(cached, pending, me) : null, me }
}

/** Una tarea de alguna lista guardada (del workspace activo) para abrirla sin conexión. */
async function findCachedTask(id: number): Promise<Task | null> {
  const ws = activeWorkspaceId()
  const prefix = ws === null ? '' : `ws:${ws}:`
  for (const key of await idbKeys('cache')) {
    if (ws === null) {
      if (key.startsWith('ws:')) continue
    } else if (!key.startsWith(prefix)) continue
    const logical = key.slice(prefix.length)
    if (!logical.startsWith('/tasks?')) continue
    const found = ((await idbGet<{ data: Task[] }>('cache', key))?.data ?? []).find((t) => t.id === id)
    if (found) return found
  }
  return null
}

/** Tipos con detalle `/{tipo}/{id}` que se pueden crear o cambiar sin conexión. */
const DETAIL_TYPES = ['docs', 'sprints', 'views', 'automations', 'dashboards', 'templates']

/** Aplica los cambios pendientes a una lectura (guardada o recién llegada). */
export async function withPending<T>(path: string, data: T | null): Promise<T | null> {
  await load()
  const [p, query = ''] = path.split('?')
  const m = /^\/tasks\/(-?\d+)$/.exec(p!)
  // Una tarea que no se abrió antes: su versión de la lista sirve de base.
  if (m && data === null) {
    const t = await findCachedTask(Number(m[1]))
    if (t) data = { ...t, subtasks: [], comments: [], statuses: [], blocked_by: [], blocking: [], time_entries: [], activity: [], mentioned_in: [], reminders: [] } as T
  }
  if (!ops.length) return data
  const ws = activeWorkspaceId()
  const pending = ops
    .map((o) => remapOp(o, ids))
    .filter((o) => ws === null || o.workspaceId === undefined || o.workspaceId === null || o.workspaceId === ws)
  if (!pending.length) return data
  const c = await ctx(pending)
  if (p === '/tree' && Array.isArray(data)) return c.tree as T
  if (p === '/tasks' && Array.isArray(data)) return overlayTaskList(query, data as Task[], pending, c) as T
  if (m) {
    const detail = overlayTaskDetail(Number(m[1]), data as TaskDetail | null, pending, c)
    if (detail && !detail.statuses.length) detail.statuses = c.tree?.flatMap((s) => s.lists).find((l) => l.id === detail.list_id)?.statuses ?? []
    return detail as T | null
  }
  if (p === '/timer') return overlayTimer(data as TimeEntry | null, pending, c) as T
  const parts = p!.split('/').filter(Boolean)
  if (parts.length === 2 && DETAIL_TYPES.includes(parts[0]!) && /^-?\d+$/.test(parts[1]!)) {
    return overlayDetail(p!, data as { id: number } | null, pending, c) as T | null
  }
  if (Array.isArray(data)) return overlayCollection(path, data as { id: number }[], pending, c) as T
  return data
}

/** Id real de algo creado sin conexión, si ya se envió. */
export async function realId(id: number): Promise<number> {
  await load()
  return ids[id] ?? id
}

/** Cambia en una ruta los ids provisionales que ya tienen id real. */
export async function realPath(path: string): Promise<string> {
  await load()
  return remapPath(path, ids)
}

/** ¿La ruta apunta a algo creado sin conexión que aún no se ha enviado? */
export async function pointsToUnsent(path: string): Promise<boolean> {
  return hasTempRef(await realPath(path))
}

// ---------- Cola ----------

/** Solo con conexión: la cuenta, importar y exportar, y las notificaciones push. */
const ONLINE_ONLY = [/^\/auth\//, /^\/tokens/, /^\/workspaces/, /^\/import/, /^\/export/, /^\/backup/, /^\/push\//, /^\/settings\/test-notification/, /\/invites/, /\/members/]

const NOUNS: Record<string, string> = {
  spaces: 'un espacio',
  folders: 'una carpeta',
  lists: 'una lista',
  statuses: 'un estado',
  fields: 'un campo',
  docs: 'un doc',
  sprints: 'un sprint',
  views: 'una vista',
  automations: 'una automatización',
  dashboards: 'un panel',
  templates: 'una plantilla',
  time: 'un registro de tiempo',
  reminders: 'un recordatorio',
  tasks: 'una tarea',
  settings: 'los ajustes',
}

/** ¿Se puede hacer sin conexión? Devuelve la etiqueta para los avisos, o null. */
export function queueable(method: string, path: string, body: unknown): string | null {
  if (method === 'GET' || ONLINE_ONLY.some((r) => r.test(path))) return null
  const b = (body ?? {}) as Record<string, unknown>
  const p = path.split('?')[0]!
  if (method === 'POST' && p === '/tasks') return `crear «${String(b.title ?? '')}»`
  if (method === 'PATCH' && /^\/tasks\/-?\d+$/.test(p)) return 'cambiar una tarea'
  if (method === 'DELETE' && /^\/tasks\/-?\d+$/.test(p)) return 'eliminar una tarea'
  if (method === 'POST' && /\/comments$/.test(p)) return 'comentar'
  if (method === 'PATCH' && /\/tasks\/-?\d+\/comments\/-?\d+$/.test(p)) return 'editar un comentario'
  if (method === 'DELETE' && /\/tasks\/-?\d+\/comments\/-?\d+$/.test(p)) return 'eliminar un comentario'
  if (/\/complete$/.test(p)) return 'completar una tarea'
  if (/\/timer$/.test(p)) return 'iniciar el temporizador'
  if (p === '/timer/stop') return 'parar el temporizador'
  if (/\/dependencies/.test(p)) return 'cambiar las dependencias de una tarea'
  if (/\/apply$/.test(p)) return 'aplicar una plantilla'
  if (/\/template$/.test(p)) return 'guardar una plantilla'
  if (p.startsWith('/inbox')) return 'marcar avisos como leídos'
  const segs = p.split('/').filter(Boolean)
  const type = method === 'POST' ? segs[segs.length - 1]! : segs[0]!
  const noun = NOUNS[type] ?? 'un elemento'
  const verb = method === 'POST' ? 'crear' : method === 'DELETE' ? 'eliminar' : 'cambiar'
  const name = b.name ?? b.title
  return typeof name === 'string' && name && method !== 'DELETE' ? `${verb} ${noun} «${name}»` : `${verb} ${noun}`
}

/** Quita de la cola lo que apunta a algo que ya no se creará (y lo que dependa de ello). */
function cancelCreated(temp: number) {
  const doomed = new Set<number>([temp])
  const refers = (o: PendingOp) => [...doomed].some((id) => new RegExp(`(^|[^\\d])${id}(?!\\d)`).test(JSON.stringify({ p: o.path, b: o.body ?? null })))
  let changed = true
  while (changed) {
    changed = false
    const keep: PendingOp[] = []
    for (const o of ops) {
      if ((o.temp !== undefined && doomed.has(o.temp)) || refers(o)) {
        if (o.temp !== undefined && !doomed.has(o.temp)) {
          doomed.add(o.temp)
          changed = true
        }
        continue
      }
      keep.push(o)
    }
    ops = keep
  }
}

let tempSeq = 0
/** Guarda un cambio para enviarlo después y devuelve el resultado provisional. */
export async function enqueue(method: PendingOp['method'], path: string, body: Record<string, unknown> | undefined, label: string): Promise<unknown> {
  await load()
  const op: PendingOp = { at: Date.now(), method, path, body, label, workspaceId: activeWorkspaceId() }
  const newTemp = () => -(Date.now() * 100 + (tempSeq++ % 100))
  if (method === 'POST') {
    op.key = crypto.randomUUID?.() ?? `${Date.now()}-${Math.random()}`
    op.temp = newTemp()
    // Una lista nueva trae sus estados: ids provisionales para poder usarlos ya.
    if (path === '/lists') op.extra = { statuses: [newTemp(), newTemp(), newTemp()] }
  }
  // Si algo se creó sin conexión y luego se borra, basta con no crearlo (ni lo que dependa).
  const target = /\/(-\d{6,})$/.exec(path)
  if (method === 'DELETE' && target && ids[Number(target[1])] === undefined) {
    cancelCreated(Number(target[1]))
    await saveQueue()
    return undefined
  }
  ops.push(op)
  await saveQueue()
  if (method === 'DELETE') return undefined
  const p = path.split('?')[0]!
  if (method === 'POST' && p === '/tasks') return (await withPending(`/tasks/${op.temp}`, null)) ?? { id: op.temp }
  if (method === 'POST' && /\/comments$/.test(p)) {
    const taskPath = p.replace(/\/comments$/, '')
    const detail = await withPending(taskPath, (await cacheGet<TaskDetail>(taskPath)) ?? null)
    return detail?.comments[detail.comments.length - 1]
  }
  const complete = /^(\/tasks\/-?\d+)\/complete$/.exec(p)
  if (complete) return await withPending(complete[1]!, (await cacheGet<TaskDetail>(complete[1]!)) ?? null)
  if (p === '/timer/stop') return null
  if (method === 'POST') {
    // Lo creado, tal como lo verá la interfaz (con lo que añade el servidor: estados, etc.).
    const pending = ops.map((o) => remapOp(o, ids))
    const c = await ctx(pending)
    if (p === '/spaces' || p === '/lists' || p === '/folders' || /\/(statuses|fields)$/.test(p)) {
      const all = c.tree ?? []
      const found =
        all.find((s) => s.id === op.temp) ??
        all.flatMap((s) => [...s.lists, ...s.folders, ...s.fields]).find((x) => x.id === op.temp) ??
        all.flatMap((s) => s.lists.flatMap((l) => l.statuses)).find((x) => x.id === op.temp)
      if (found) return found
    }
    return provisional(op, c) ?? { id: op.temp }
  }
  const cached = (await cacheGet<{ id: number }>(path)) ?? null
  return (await withPending(path, cached)) ?? { id: Number(path.split('/').pop()), ...(body ?? {}) }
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
export async function flush(send: (op: PendingOp) => Promise<SendResult>, after?: (op: PendingOp, res: SendResult) => Promise<void>): Promise<boolean> {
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
        const json = res.json as { id?: number; statuses?: { id: number }[] } | null
        if (op.temp !== undefined && typeof json?.id === 'number') ids[op.temp] = json.id
        op.extra?.statuses?.forEach((temp, i) => {
          const real = json?.statuses?.[i]?.id
          if (typeof real === 'number') ids[temp] = real
        })
        await after?.(op, res)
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
  setActiveWorkspaceId(null)
  await clearOffline()
}
