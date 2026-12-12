// Cambios pendientes (hechos sin conexión) aplicados sobre los datos guardados, para que lo que
// se ve ya los incluya. Funciones puras.

import type { Comment, SpaceTree, Task, TaskDetail, UserRef } from './types'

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
}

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

/** Cambia ids provisionales por los reales en una operación pendiente. */
export function remapOp(op: PendingOp, ids: Record<number, number>): PendingOp {
  const path = op.path.replace(/\/tasks\/(-\d+)/, (m, id: string) => (ids[Number(id)] !== undefined ? `/tasks/${ids[Number(id)]}` : m))
  let body = op.body
  if (body) {
    body = { ...body }
    for (const k of ['parent_id', 'task_id']) {
      const v = body[k]
      if (typeof v === 'number' && v < 0 && ids[v] !== undefined) body[k] = ids[v]
    }
  }
  return { ...op, path, body }
}
