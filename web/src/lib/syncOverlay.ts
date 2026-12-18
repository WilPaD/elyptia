// Cambios pendientes (hechos sin conexión) aplicados sobre los datos guardados, para que lo que
// se ve ya los incluya. Funciones puras.

import type { Comment, CustomField, Doc, Folder, List, Space, SpaceTree, Status, Task, TaskDetail, TimeEntry, UserRef } from './types'

export interface PendingOp {
  /** Cuándo se hizo (ms). */
  at: number
  method: 'POST' | 'PATCH' | 'DELETE'
  path: string
  body?: Record<string, unknown>
  /** Clave para no duplicar creaciones al reintentar. */
  key?: string
  /** Id provisional (negativo) de lo creado. */
  temp?: number
  /** Para los avisos: «crear «Comprar pan»». */
  label: string
  /** Ids provisionales de lo que el servidor crea por su cuenta (los estados de una lista nueva). */
  extra?: { statuses?: number[] }
  /** Workspace al que pertenece el cambio (para enviarlo con su contexto aunque se cambie de workspace). */
  workspaceId?: number | null
}

/** Los ids provisionales son negativos y grandes (no se confunden con otros números negativos). */
export const isTempId = (n: unknown): n is number => typeof n === 'number' && Number.isInteger(n) && n < -100_000
const TEMP_IN_TEXT = /-\d{6,}/g

/** Estados que el servidor crea en cada lista nueva. */
export const DEFAULT_STATUSES: [string, string, boolean][] = [
  ['Por hacer', '#94a3b8', false],
  ['En progreso', '#3b82f6', false],
  ['Hecho', '#22c55e', true],
]

export interface OverlayCtx {
  tree: SpaceTree[] | null
  me: UserRef | null
}

const iso = (ms: number) => new Date(ms).toISOString()

function listOf(ctx: OverlayCtx, listId: number) {
  for (const s of ctx.tree ?? []) {
    const l = s.lists.find((x) => x.id === listId)
    if (l) return { space: s, list: l }
  }
  return null
}

/** Aplica un parche a una tarea, completando nombres de estado, lista y responsables. */
export function mergeTask<T extends Task>(t: T, patch: Record<string, unknown>, ctx: OverlayCtx, at: number): T {
  const out: T = { ...t, updated_at: iso(at) }
  const simple = ['title', 'description', 'priority', 'start_date', 'due_date', 'tags', 'points', 'sprint_id', 'recurrence', 'position', 'parent_id'] as const
  for (const k of simple) if (k in patch) (out as Record<string, unknown>)[k] = patch[k]
  if (typeof patch.list_id === 'number' && patch.list_id !== t.list_id) {
    const found = listOf(ctx, patch.list_id)
    out.list_id = patch.list_id
    if (found) {
      out.list_name = found.list.name
      if (!('status_id' in patch)) {
        const first = found.list.statuses[0]
        if (first) Object.assign(out, { status_id: first.id, status_name: first.name, status_color: first.color, is_done: first.is_done })
      }
    }
  }
  if (typeof patch.status_id === 'number') {
    const st = listOf(ctx, out.list_id)?.list.statuses.find((s) => s.id === patch.status_id)
    out.status_id = patch.status_id
    if (st) Object.assign(out, { status_name: st.name, status_color: st.color, is_done: st.is_done })
  }
  if (Array.isArray(patch.assignees)) {
    const members = listOf(ctx, out.list_id)?.space.members ?? []
    out.assignees = (patch.assignees as number[]).map((id) => members.find((m) => m.id === id)).filter((m): m is NonNullable<typeof m> => !!m).map((m) => ({ id: m.id, username: m.username, name: m.name }))
  }
  if (patch.fields && typeof patch.fields === 'object') {
    const fields = { ...out.fields }
    for (const [k, v] of Object.entries(patch.fields as Record<string, unknown>)) {
      if (v === null) delete fields[k]
      else fields[k] = v
    }
    out.fields = fields
  }
  return out
}

/** Tarea provisional a partir de una creación pendiente. */
export function buildTask(op: PendingOp, ctx: OverlayCtx, parentList?: number): Task | null {
  const b = op.body ?? {}
  const listId = (b.list_id as number | undefined) ?? parentList
  if (listId === undefined || op.temp === undefined) return null
  const found = listOf(ctx, listId)
  const statuses = found?.list.statuses ?? []
  const st = statuses.find((s) => s.id === b.status_id) ?? statuses[0]
  const base: Task = {
    id: op.temp,
    list_id: listId,
    list_name: found?.list.name ?? '',
    space_id: found?.space.id ?? 0,
    parent_id: (b.parent_id as number | undefined) ?? null,
    status_id: st?.id ?? 0,
    status_name: st?.name ?? '',
    status_color: st?.color ?? '#94a3b8',
    is_done: st?.is_done ?? false,
    title: String(b.title ?? ''),
    description: String(b.description ?? ''),
    priority: 0,
    start_date: null,
    due_date: null,
    recurrence: null,
    tags: [],
    sprint_id: null,
    points: null,
    completed_at: null,
    assignees: [],
    fields: {},
    position: Number.MAX_SAFE_INTEGER,
    subtask_count: 0,
    blocked: false,
    time_spent: 0,
    created_at: iso(op.at),
    updated_at: iso(op.at),
    created_by_name: ctx.me?.name ?? null,
    updated_by_name: ctx.me?.name ?? null,
    created_via: null,
    updated_via: null,
  }
  const { list_id: _l, parent_id: _p, title: _t, description: _d, status_id: _s, ...rest } = b
  return mergeTask(base, rest, ctx, op.at)
}

/** Completar (`POST /tasks/{id}/complete`): pasa al primer estado terminado de su lista. */
function markDone<T extends Task>(t: T, ctx: OverlayCtx, at: number): T {
  const done = listOf(ctx, t.list_id)?.list.statuses.find((s) => s.is_done)
  if (!done) return { ...t, is_done: true }
  return mergeTask(t, { status_id: done.id }, ctx, at)
}

const completeOf = (op: PendingOp) => {
  const m = op.method === 'POST' ? /^\/tasks\/(-?\d+)\/complete$/.exec(op.path) : null
  return m ? Number(m[1]) : null
}

const taskIdOf = (path: string) => {
  const m = /^\/tasks\/(-?\d+)(\/comments)?$/.exec(path.split('?')[0]!)
  return m ? { id: Number(m[1]), comments: !!m[2] } : null
}

/** Lista de tareas (`/tasks?…`) con los cambios pendientes. */
export function overlayTaskList(query: string, tasks: Task[], ops: PendingOp[], ctx: OverlayCtx): Task[] {
  const q = new URLSearchParams(query)
  const listId = q.get('list_id') ? Number(q.get('list_id')) : null
  const parentId = q.get('parent_id') ? Number(q.get('parent_id')) : null
  const topLevel = q.get('top_level') === 'true'
  const text = q.get('q')?.toLowerCase() ?? null
  let out = [...tasks]
  const parentListOf = (pid: number) => out.find((t) => t.id === pid)?.list_id
  for (const op of ops) {
    if (op.method === 'POST' && op.path === '/tasks') {
      const pid = op.body?.parent_id as number | undefined
      const t = buildTask(op, ctx, pid !== undefined ? parentListOf(pid) : undefined)
      if (!t) continue
      // El contador de la tarea padre cuenta aunque la subtarea no se muestre en esta lista.
      if (t.parent_id !== null) out = out.map((x) => (x.id === t.parent_id ? { ...x, subtask_count: x.subtask_count + 1 } : x))
      if (listId !== null && t.list_id !== listId) continue
      if (parentId !== null && t.parent_id !== parentId) continue
      if (topLevel && t.parent_id !== null) continue
      if (text && !t.title.toLowerCase().includes(text)) continue
      out.push(t)
      continue
    }
    const completed = completeOf(op)
    if (completed !== null) {
      out = out.map((t) => (t.id === completed ? markDone(t, ctx, op.at) : t))
      continue
    }
    const target = taskIdOf(op.path)
    if (!target || target.comments) continue
    if (op.method === 'DELETE') out = out.filter((t) => t.id !== target.id)
    if (op.method === 'PATCH') {
      out = out.map((t) => (t.id === target.id ? mergeTask(t, op.body ?? {}, ctx, op.at) : t))
      if (listId !== null) out = out.filter((t) => t.list_id === listId)
    }
  }
  return out
}

/** Detalle de una tarea (`/tasks/{id}`) con los cambios pendientes. `detail` es null si no se tiene. */
export function overlayTaskDetail(id: number, detail: TaskDetail | null, ops: PendingOp[], ctx: OverlayCtx): TaskDetail | null {
  let out = detail
  if (!out) {
    const create = ops.find((o) => o.method === 'POST' && o.path === '/tasks' && o.temp === id)
    const t = create && buildTask(create, ctx)
    if (!t) return null
    const statuses = listOf(ctx, t.list_id)?.list.statuses ?? []
    out = { ...t, subtasks: [], comments: [], statuses, blocked_by: [], blocking: [], time_entries: [], activity: [], mentioned_in: [], reminders: [] }
  }
  for (const op of ops) {
    if (op.method === 'POST' && op.path === '/tasks' && op.body?.parent_id === id) {
      const t = buildTask(op, ctx, out.list_id)
      if (t) out = { ...out, subtasks: [...out.subtasks, t] }
      continue
    }
    const completed = completeOf(op)
    if (completed !== null) {
      if (completed === id) out = markDone(out, ctx, op.at)
      else out = { ...out, subtasks: out.subtasks.map((s) => (s.id === completed ? markDone(s, ctx, op.at) : s)) }
      continue
    }
    const sub = /^\/tasks\/(-?\d+)\/(time|reminders)$/.exec(op.path)
    if (sub && Number(sub[1]) === id && op.method === 'POST') {
      const item = provisional(op, ctx)
      if (item && sub[2] === 'time') out = { ...out, time_entries: [...out.time_entries, item as unknown as TimeEntry], time_spent: out.time_spent + Number(item.duration ?? 0) }
      if (item && sub[2] === 'reminders') out = { ...out, reminders: [...out.reminders, item as unknown as TaskDetail['reminders'][number]] }
      continue
    }
    const commentPath = /^\/tasks\/(-?\d+)\/comments\/(-?\d+)$/.exec(op.path)
    if (commentPath && Number(commentPath[1]) === id) {
      const cid = Number(commentPath[2])
      if (op.method === 'PATCH') {
        out = {
          ...out,
          comments: out.comments.map((c) =>
            c.id === cid ? { ...c, body: String(op.body?.body ?? c.body), edited_at: iso(op.at) } : c,
          ),
        }
      } else if (op.method === 'DELETE') {
        out = { ...out, comments: out.comments.filter((c) => c.id !== cid) }
      }
      continue
    }
    const target = taskIdOf(op.path)
    if (!target) continue
    if (target.id === id && target.comments && op.method === 'POST') {
      const c: Comment = {
        id: op.temp ?? -op.at,
        task_id: id,
        author: ctx.me?.name ?? '',
        user_id: ctx.me?.id ?? null,
        via: null,
        body: String(op.body?.body ?? ''),
        created_at: iso(op.at),
        edited_at: null,
      }
      out = { ...out, comments: [...out.comments, c] }
    } else if (target.id === id && op.method === 'PATCH') {
      out = mergeTask(out, op.body ?? {}, ctx, op.at)
    } else if (op.method === 'PATCH' && out.subtasks.some((s) => s.id === target.id)) {
      out = { ...out, subtasks: out.subtasks.map((s) => (s.id === target.id ? mergeTask(s, op.body ?? {}, ctx, op.at) : s)) }
    } else if (op.method === 'DELETE') {
      out = { ...out, subtasks: out.subtasks.filter((s) => s.id !== target.id) }
    }
  }
  return out
}

/** Cambia ids provisionales por los reales en cualquier valor (números y claves de objetos). */
export function remapValue<T>(v: T, ids: Record<number, number>): T {
  if (isTempId(v)) return (ids[v] ?? v) as T
  if (Array.isArray(v)) return v.map((x) => remapValue(x, ids)) as T
  if (v && typeof v === 'object') {
    const out: Record<string, unknown> = {}
    for (const [k, x] of Object.entries(v as Record<string, unknown>)) {
      const key = /^-\d{6,}$/.test(k) && ids[Number(k)] !== undefined ? String(ids[Number(k)]) : k
      out[key] = remapValue(x, ids)
    }
    return out as T
  }
  return v
}

/** Cambia ids provisionales por los reales en una ruta (`/lists/-123/views`, `?list_id=-123`). */
export function remapPath(path: string, ids: Record<number, number>): string {
  return path.replace(TEMP_IN_TEXT, (m) => (ids[Number(m)] !== undefined ? String(ids[Number(m)]) : m))
}

/** ¿La ruta apunta a algo que todavía solo existe en este dispositivo? */
export const hasTempRef = (path: string) => /(^|[/=])-\d{6,}/.test(path)

/** Cambia ids provisionales por los reales en una operación pendiente. */
export function remapOp(op: PendingOp, ids: Record<number, number>): PendingOp {
  return { ...op, path: remapPath(op.path, ids), body: op.body === undefined ? undefined : remapValue(op.body, ids) }
}

// ---------- Árbol de espacios ----------

const maxPos = (xs: { position: number }[]) => xs.reduce((m, x) => Math.max(m, x.position), 0)
const pick = <T extends object>(target: T, patch: Record<string, unknown>, keys: string[]): T => {
  const out = { ...target } as Record<string, unknown>
  for (const k of keys) if (k in patch && patch[k] !== undefined) out[k] = patch[k]
  return out as T
}
const seg = (path: string) => path.split('?')[0]!.split('/').filter(Boolean)

/** Lista provisional (con los estados que el servidor creará). */
function buildList(op: PendingOp, spaceId: number): List {
  const b = op.body ?? {}
  const temps = op.extra?.statuses ?? []
  return {
    id: op.temp!,
    space_id: spaceId,
    folder_id: (b.folder_id as number | null | undefined) ?? null,
    name: String(b.name ?? ''),
    position: Number.MAX_SAFE_INTEGER / 2,
    created_at: iso(op.at),
    statuses: DEFAULT_STATUSES.map(([name, color, done], i) => ({ id: temps[i] ?? op.temp! - 1 - i, list_id: op.temp!, name, color, position: i + 1, is_done: done })),
  }
}

/** Árbol (`/tree`) con los espacios, carpetas, listas, estados y campos pendientes. */
export function overlayTree(tree: SpaceTree[], ops: PendingOp[], me: UserRef | null): SpaceTree[] {
  let out: SpaceTree[] = tree.map((s) => ({ ...s, folders: [...s.folders], lists: s.lists.map((l) => ({ ...l, statuses: [...l.statuses] })), fields: [...s.fields] }))
  const space = (id: unknown) => out.find((s) => s.id === id)
  const listById = (id: number) => out.flatMap((s) => s.lists).find((l) => l.id === id)
  for (const op of ops) {
    const p = seg(op.path)
    const b = op.body ?? {}
    const id = Number(p[1])
    if (op.method === 'POST' && op.path === '/spaces' && op.temp !== undefined) {
      const s: Space = { id: op.temp, name: String(b.name ?? ''), color: String(b.color ?? '#14b8a6'), position: maxPos(out) + 1, created_at: iso(op.at), agent_instructions: '' }
      out.push({ ...s, role: 'owner', folders: [], lists: [], fields: [], members: me ? [{ ...me, role: 'owner', can_login: true }] : [] })
    } else if (p[0] === 'spaces' && p.length === 2 && op.method === 'PATCH') {
      out = out.map((s) => (s.id === id ? pick(s, b, ['name', 'color', 'position', 'agent_instructions']) : s))
    } else if (p[0] === 'spaces' && p.length === 2 && op.method === 'DELETE') {
      out = out.filter((s) => s.id !== id)
    } else if (op.method === 'POST' && op.path === '/folders' && op.temp !== undefined) {
      const s = space(b.space_id)
      if (s) s.folders.push({ id: op.temp, space_id: s.id, name: String(b.name ?? ''), position: maxPos(s.folders) + 1, created_at: iso(op.at) } satisfies Folder)
    } else if (p[0] === 'folders' && p.length === 2 && op.method !== 'POST') {
      for (const s of out) {
        if (op.method === 'PATCH') s.folders = s.folders.map((f) => (f.id === id ? pick(f, b, ['name', 'position']) : f))
        else {
          s.folders = s.folders.filter((f) => f.id !== id)
          s.lists = s.lists.filter((l) => l.folder_id !== id)
        }
      }
    } else if (op.method === 'POST' && op.path === '/lists' && op.temp !== undefined) {
      const s = space(b.space_id)
      if (s) s.lists.push(buildList(op, s.id))
    } else if (p[0] === 'lists' && p.length === 2 && op.method === 'PATCH') {
      const l = listById(id)
      if (!l) continue
      const moved = pick(l, b, ['name', 'position', 'folder_id'])
      for (const s of out) s.lists = s.lists.filter((x) => x.id !== id)
      const target = space(typeof b.space_id === 'number' ? b.space_id : l.space_id)
      target?.lists.push({ ...moved, space_id: target.id })
    } else if (p[0] === 'lists' && p.length === 2 && op.method === 'DELETE') {
      for (const s of out) s.lists = s.lists.filter((l) => l.id !== id)
    } else if (op.method === 'POST' && p[0] === 'lists' && p[2] === 'statuses' && op.temp !== undefined) {
      const l = listById(id)
      if (l) l.statuses.push({ id: op.temp, list_id: l.id, name: String(b.name ?? ''), color: String(b.color ?? '#94a3b8'), position: maxPos(l.statuses) + 1, is_done: !!b.is_done } satisfies Status)
    } else if (p[0] === 'statuses' && p.length === 2 && op.method !== 'POST') {
      for (const l of out.flatMap((s) => s.lists)) {
        l.statuses = op.method === 'PATCH' ? l.statuses.map((x) => (x.id === id ? pick(x, b, ['name', 'color', 'is_done', 'position']) : x)) : l.statuses.filter((x) => x.id !== id)
      }
    } else if (op.method === 'POST' && p[0] === 'spaces' && p[2] === 'fields' && op.temp !== undefined) {
      const s = space(id)
      const options = ((b.options as { id?: string; name?: string; color?: string | null }[] | undefined) ?? []).map((o, i) => ({ id: o.id ?? `nueva-${i}`, name: String(o.name ?? ''), color: o.color ?? null }))
      if (s) {
        const scope = { list_id: (b.list_id as number | null | undefined) ?? null, folder_id: (b.folder_id as number | null | undefined) ?? null }
        s.fields.push({ id: op.temp, space_id: s.id, name: String(b.name ?? ''), kind: b.kind as CustomField['kind'], options, position: maxPos(s.fields) + 1, ...scope })
      }
    } else if (p[0] === 'fields' && p.length === 2 && op.method !== 'POST') {
      for (const s of out) s.fields = op.method === 'PATCH' ? s.fields.map((f) => (f.id === id ? pick(f, b, ['name', 'options', 'position']) : f)) : s.fields.filter((f) => f.id !== id)
    }
  }
  const byPos = (a: { position: number }, c: { position: number }) => a.position - c.position
  out.sort(byPos)
  for (const s of out) {
    s.folders.sort(byPos)
    s.lists.sort(byPos)
    for (const l of s.lists) l.statuses.sort(byPos)
  }
  return out
}

// ---------- Colecciones y detalles genéricos ----------

/** Objeto provisional de una creación pendiente (la forma que devolvería el servidor). */
export function provisional(op: PendingOp, ctx: OverlayCtx): Record<string, unknown> | null {
  if (op.method !== 'POST' || op.temp === undefined) return null
  const b = op.body ?? {}
  const p = seg(op.path)
  const base = { ...b, id: op.temp }
  const now = iso(op.at)
  if (op.path === '/docs') {
    const d: Doc = {
      id: op.temp, space_id: Number(b.space_id), title: String(b.title ?? ''), position: Number.MAX_SAFE_INTEGER / 2,
      parent_id: (b.parent_id as number | null | undefined) ?? null, list_id: b.parent_id ? null : ((b.list_id as number | null | undefined) ?? null),
      updated_at: now, updated_by_name: ctx.me?.name ?? null, updated_via: null,
      content: { type: 'doc', content: [{ type: 'paragraph' }] }, markdown: String(b.markdown ?? ''),
      created_at: now, created_by_name: ctx.me?.name ?? null, created_via: null, mentions: [],
    }
    return d as unknown as Record<string, unknown>
  }
  if (p[0] === 'spaces' && p[2] === 'sprints') return { goal: '', ...base, space_id: Number(p[1]) }
  if (p[0] === 'lists' && p[2] === 'views') return { config: {}, ...base, list_id: Number(p[1]), position: Number.MAX_SAFE_INTEGER / 2 }
  if (p[0] === 'spaces' && p[2] === 'automations') return { list_id: null, enabled: true, conditions: [], ...base, space_id: Number(p[1]), run_count: 0, last_run_at: null, last_error: null }
  if (p[0] === 'spaces' && p[2] === 'dashboards') return { widgets: [], ...base, space_id: Number(p[1]), position: Number.MAX_SAFE_INTEGER / 2 }
  if (p[0] === 'tasks' && p[2] === 'time') {
    const minutes = Number(b.minutes ?? 0)
    const start = typeof b.started_at === 'string' ? b.started_at : iso(op.at - minutes * 60_000)
    return { id: op.temp, task_id: Number(p[1]), task_title: '', user_id: ctx.me?.id ?? 0, user_name: ctx.me?.name ?? '', started_at: start, ended_at: iso(new Date(start).getTime() + minutes * 60_000), duration: minutes * 60, note: String(b.note ?? ''), via: null } satisfies TimeEntry
  }
  if (p[0] === 'tasks' && p[2] === 'timer') {
    return { id: op.temp, task_id: Number(p[1]), task_title: '', user_id: ctx.me?.id ?? 0, user_name: ctx.me?.name ?? '', started_at: now, ended_at: null, duration: 0, note: '', via: null } satisfies TimeEntry
  }
  if (p[0] === 'tasks' && p[2] === 'reminders') return { note: '', ...base, task_id: Number(p[1]), task_title: '', user_id: ctx.me?.id ?? 0, sent_at: null }
  return base
}

/**
 * Colección (`/docs?space_id=1`, `/spaces/1/sprints`, `/lists/3/views`…) con lo pendiente: se
 * añade lo creado en esa misma ruta y se aplican cambios y borrados de sus elementos
 * (`/sprints/5`, `/views/7`…).
 */
export function overlayCollection<T extends { id: number }>(path: string, items: T[], ops: PendingOp[], ctx: OverlayCtx): T[] {
  const [p, query = ''] = path.split('?')
  const q = new URLSearchParams(query)
  const type = seg(p!).at(-1)
  let out = [...items]
  for (const op of ops) {
    const s = seg(op.path)
    if (op.method === 'POST' && op.path === p) {
      const item = provisional(op, ctx)
      if (!item) continue
      let ok = true
      for (const [k, v] of q) {
        if (k === 'q') ok &&= String(item.title ?? item.name ?? '').toLowerCase().includes(v.toLowerCase())
        else if (k in item && String(item[k]) !== v) ok = false
      }
      if (ok) out.push(item as unknown as T)
    } else if (s.length === 2 && s[0] === type) {
      const id = Number(s[1])
      if (op.method === 'DELETE') out = out.filter((x) => x.id !== id)
      if (op.method === 'PATCH') out = out.map((x) => (x.id === id ? { ...x, ...(op.body ?? {}), id } : x))
    }
  }
  return out
}

/** Detalle (`/docs/5`, `/sprints/2`…) con lo pendiente; `null` si se borró o no se tiene. */
export function overlayDetail<T extends { id: number }>(path: string, data: T | null, ops: PendingOp[], ctx: OverlayCtx): T | null {
  const [type, raw] = seg(path)
  const id = Number(raw)
  let out = data
  for (const op of ops) {
    if (!out && op.temp === id && op.method === 'POST' && seg(op.path)[0] === type) out = provisional(op, ctx) as unknown as T
    const s = seg(op.path)
    if (s.length === 2 && s[0] === type && Number(s[1]) === id) {
      if (op.method === 'DELETE') return null
      if (op.method === 'PATCH' && out) out = { ...out, ...(op.body ?? {}), id, updated_at: iso(op.at) }
    }
  }
  return out
}

/** Temporizador en marcha (`/timer`) con los inicios y paradas pendientes. */
export function overlayTimer(data: TimeEntry | null, ops: PendingOp[], ctx: OverlayCtx): TimeEntry | null {
  let out = data
  for (const op of ops) {
    const s = seg(op.path)
    if (op.method === 'POST' && s[0] === 'tasks' && s[2] === 'timer') out = provisional(op, ctx) as unknown as TimeEntry
    if (op.method === 'POST' && op.path === '/timer/stop') out = null
  }
  return out
}
