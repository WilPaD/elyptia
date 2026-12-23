// Filtros, orden y agrupación de tareas. Funciones puras: las usan todas las vistas.

import { PRIORITIES } from './format'
import type {
  CustomField,
  Filter,
  GroupBy,
  Member,
  Priority,
  SortField,
  Status,
  Task,
  ViewConfig,
  ViewKind,
} from './types'

export const BASE_COLUMNS = ['status', 'assignees', 'start_date', 'due_date', 'priority', 'tags', 'time'] as const

export const DEFAULT_CONFIG: ViewConfig = {
  filters: [],
  match: 'all',
  sort: { field: 'manual', dir: 'asc' },
  group: 'status',
  showClosed: true,
  columns: ['status', 'assignees', 'due_date', 'priority', 'tags'],
}

/** Completa una configuración parcial (vistas guardadas antiguas o incompletas). */
export function normalizeConfig(c: Partial<ViewConfig> | undefined, kind: ViewKind): ViewConfig {
  const config: ViewConfig = {
    ...DEFAULT_CONFIG,
    ...(c ?? {}),
    filters: Array.isArray(c?.filters) ? c.filters : [],
    sort: c?.sort?.field ? c.sort : { ...DEFAULT_CONFIG.sort },
    columns: Array.isArray(c?.columns) ? c.columns : [...DEFAULT_CONFIG.columns],
  }
  // El tablero siempre agrupa por estado (son sus columnas).
  if (kind === 'board') config.group = 'status'
  if (kind === 'table' && !c?.group) config.group = 'none'
  return config
}

export interface Ctx {
  meId: number | null
  /** AAAA-MM-DD */
  today: string
  statuses: Status[]
  fields: CustomField[]
  members: Member[]
}

// ---------- Fechas ----------

export function addDays(day: string, n: number): string {
  const [y = 0, m = 1, d = 1] = day.split('-').map(Number)
  const date = new Date(Date.UTC(y, m - 1, d + n))
  return date.toISOString().slice(0, 10)
}

export function daysBetween(a: string, b: string): number {
  const toUtc = (s: string) => {
    const [y = 0, m = 1, d = 1] = s.split('-').map(Number)
    return Date.UTC(y, m - 1, d)
  }
  return Math.round((toUtc(b) - toUtc(a)) / 86_400_000)
}

// ---------- Filtros ----------

function fieldValue(task: Task, field: string): unknown {
  return task.fields[field.slice(3)]
}

function isEmpty(v: unknown): boolean {
  return v === undefined || v === null || v === '' || (Array.isArray(v) && v.length === 0)
}

function asIds(value: unknown, ctx: Ctx): number[] {
  const list = Array.isArray(value) ? value : value === undefined ? [] : [value]
  return list.map((v) => (v === 'me' ? ctx.meId : Number(v))).filter((v): v is number => v !== null && !Number.isNaN(v))
}

export function matchFilter(task: Task, f: Filter, ctx: Ctx): boolean {
  switch (f.field) {
    case 'status': {
      const ids = asIds(f.value, ctx)
      return f.op === 'is_not' ? !ids.includes(task.status_id) : ids.includes(task.status_id)
    }
    case 'priority': {
      const ids = asIds(f.value, ctx)
      return f.op === 'is_not' ? !ids.includes(task.priority) : ids.includes(task.priority)
    }
    case 'assignee': {
      const mine = task.assignees.map((u) => u.id)
      if (f.op === 'empty') return mine.length === 0
      if (f.op === 'not_empty') return mine.length > 0
      const ids = asIds(f.value, ctx)
      const any = mine.some((id) => ids.includes(id))
      return f.op === 'is_not' ? !any : any
    }
    case 'due': {
      const d = task.due_date
      switch (f.op) {
        case 'overdue':
          return !!d && d < ctx.today && !task.is_done
        case 'today':
          return d === ctx.today
        case 'next_7':
          return !!d && d >= ctx.today && d <= addDays(ctx.today, 6)
        case 'no_date':
          return !d
        case 'has_date':
          return !!d
        case 'before':
          return !!d && typeof f.value === 'string' && d < f.value
        case 'after':
          return !!d && typeof f.value === 'string' && d > f.value
      }
      return true
    }
    case 'tag': {
      const tag = String(f.value ?? '').toLowerCase()
      const has = task.tags.some((t) => t.toLowerCase() === tag)
      return f.op === 'not_has' ? !has : has
    }
  }
  if (f.field.startsWith('cf:')) {
    const v = fieldValue(task, f.field)
    switch (f.op) {
      case 'empty':
        return isEmpty(v)
      case 'not_empty':
        return !isEmpty(v)
      case 'is':
        return Array.isArray(v) ? v.includes(f.value) : v === f.value
      case 'is_not':
        return Array.isArray(v) ? !v.includes(f.value) : v !== f.value
      case 'contains':
        return String(v ?? '').toLowerCase().includes(String(f.value ?? '').toLowerCase())
      case 'gt':
        return !isEmpty(v) && (v as number | string) > (f.value as number | string)
      case 'lt':
        return !isEmpty(v) && (v as number | string) < (f.value as number | string)
    }
  }
  return true
}

export function applyFilters(tasks: Task[], config: ViewConfig, ctx: Ctx): Task[] {
  return tasks.filter((t) => {
    if (!config.showClosed && t.is_done) return false
    if (!config.filters.length) return true
    return config.match === 'any'
      ? config.filters.some((f) => matchFilter(t, f, ctx))
      : config.filters.every((f) => matchFilter(t, f, ctx))
  })
}

// ---------- Orden ----------

function sortKey(task: Task, field: SortField): string | number | null {
  switch (field) {
    case 'manual':
      return task.position
    case 'title':
      return task.title.toLocaleLowerCase('es')
    case 'priority':
      // Sin prioridad (0) al final
      return task.priority === 0 ? null : task.priority
    case 'due_date':
    case 'start_date':
    case 'created_at':
    case 'updated_at':
      return task[field] ?? null
  }
  const v = fieldValue(task, field)
  if (isEmpty(v)) return null
  return typeof v === 'number' ? v : String(v).toLocaleLowerCase('es')
}

export function sortTasks(tasks: Task[], sort: ViewConfig['sort']): Task[] {
  const dir = sort.dir === 'desc' ? -1 : 1
  return [...tasks].sort((a, b) => {
    const ka = sortKey(a, sort.field)
    const kb = sortKey(b, sort.field)
    // Los vacíos siempre al final, sea cual sea la dirección.
    if (ka === null && kb !== null) return 1
    if (kb === null && ka !== null) return -1
    if (ka !== null && kb !== null && ka !== kb) {
      const c = typeof ka === 'number' && typeof kb === 'number' ? ka - kb : String(ka).localeCompare(String(kb), 'es')
      if (c !== 0) return c * dir
    }
    return a.position - b.position || a.id - b.id
  })
}

// ---------- Agrupación ----------

export interface Group {
  key: string
  label: string
  color?: string
  /** Estado del grupo (para crear tareas en él). */
  statusId?: number
  tasks: Task[]
}

export function groupTasks(tasks: Task[], group: GroupBy, ctx: Ctx, showClosed = true): Group[] {
  switch (group) {
    case 'none':
      return [{ key: 'all', label: 'Todas las tareas', tasks }]
    case 'status':
      return ctx.statuses
        .filter((s) => showClosed || !s.is_done)
        .map((s) => ({
          key: `s${s.id}`,
          label: s.name,
          color: s.color,
          statusId: s.id,
          tasks: tasks.filter((t) => t.status_id === s.id),
        }))
    case 'priority':
      return [1, 2, 3, 4, 0].map((p) => {
        const info = PRIORITIES[p]!
        return { key: `p${p}`, label: info.label, color: info.color, tasks: tasks.filter((t) => t.priority === p) }
      })
    case 'assignee': {
      const groups: Group[] = ctx.members.map((m) => ({
        key: `u${m.id}`,
        label: m.name,
        tasks: tasks.filter((t) => t.assignees.some((u) => u.id === m.id)),
      }))
      groups.push({ key: 'u0', label: 'Sin asignar', tasks: tasks.filter((t) => !t.assignees.length) })
      return groups.filter((g) => g.tasks.length || g.key === 'u0')
    }
    case 'due': {
      const week = addDays(ctx.today, 6)
      const bucket = (t: Task) =>
        !t.due_date ? 4 : t.due_date < ctx.today ? 0 : t.due_date === ctx.today ? 1 : t.due_date <= week ? 2 : 3
      const defs = [
        ['Vencidas', 'var(--danger)'],
        ['Hoy', 'var(--warning)'],
        ['Próximos 7 días', 'var(--accent)'],
        ['Más adelante', 'var(--muted)'],
        ['Sin fecha', 'var(--faint)'],
      ] as const
      return defs.map(([label, color], i) => ({
        key: `d${i}`,
        label,
        color,
        tasks: tasks.filter((t) => bucket(t) === i),
      }))
    }
  }
  const field = ctx.fields.find((f) => `cf:${f.id}` === group)
  if (!field) return [{ key: 'all', label: 'Todas las tareas', tasks }]
  const empty: Group = { key: 'none', label: 'Sin valor', tasks: [] }
  if (field.kind === 'select') {
    const groups: Group[] = field.options.map((o) => ({
      key: o.id,
      label: o.name,
      color: o.color ?? undefined,
      tasks: tasks.filter((t) => t.fields[String(field.id)] === o.id),
    }))
    empty.tasks = tasks.filter((t) => isEmpty(t.fields[String(field.id)]))
    return [...groups, empty]
  }
  const byValue = new Map<string, Group>()
  for (const t of tasks) {
    const v = t.fields[String(field.id)]
    if (isEmpty(v)) {
      empty.tasks.push(t)
      continue
    }
    const key = JSON.stringify(v)
    const label = field.kind === 'checkbox' ? 'Sí' : field.kind === 'person' ? (ctx.members.find((m) => m.id === v)?.name ?? '?') : String(v)
    if (!byValue.has(key)) byValue.set(key, { key, label, tasks: [] })
    byValue.get(key)!.tasks.push(t)
  }
  return [...[...byValue.values()].sort((a, b) => a.label.localeCompare(b.label, 'es')), empty]
}

// ---------- Etiquetas para la interfaz ----------

export const FILTER_OPS: Record<string, { op: string; label: string; needsValue: boolean }[]> = {
  status: [
    { op: 'is', label: 'es', needsValue: true },
    { op: 'is_not', label: 'no es', needsValue: true },
  ],
  priority: [
    { op: 'is', label: 'es', needsValue: true },
    { op: 'is_not', label: 'no es', needsValue: true },
  ],
  assignee: [
    { op: 'is', label: 'es', needsValue: true },
    { op: 'is_not', label: 'no es', needsValue: true },
    { op: 'empty', label: 'sin asignar', needsValue: false },
    { op: 'not_empty', label: 'asignada', needsValue: false },
  ],
  due: [
    { op: 'overdue', label: 'vencida', needsValue: false },
    { op: 'today', label: 'hoy', needsValue: false },
    { op: 'next_7', label: 'próximos 7 días', needsValue: false },
    { op: 'no_date', label: 'sin fecha', needsValue: false },
    { op: 'has_date', label: 'con fecha', needsValue: false },
    { op: 'before', label: 'antes de', needsValue: true },
    { op: 'after', label: 'después de', needsValue: true },
  ],
  tag: [
    { op: 'has', label: 'tiene', needsValue: true },
    { op: 'not_has', label: 'no tiene', needsValue: true },
  ],
  cf: [
    { op: 'is', label: 'es', needsValue: true },
    { op: 'is_not', label: 'no es', needsValue: true },
    { op: 'contains', label: 'contiene', needsValue: true },
    { op: 'gt', label: 'mayor que', needsValue: true },
    { op: 'lt', label: 'menor que', needsValue: true },
    { op: 'empty', label: 'vacío', needsValue: false },
    { op: 'not_empty', label: 'con valor', needsValue: false },
  ],
}

export function opsFor(field: string): { op: string; label: string; needsValue: boolean }[] {
  return FILTER_OPS[field.startsWith('cf:') ? 'cf' : field] ?? []
}

export function columnLabel(col: string, fields: CustomField[]): string {
  const labels: Record<string, string> = {
    status: 'Estado',
    assignees: 'Responsables',
    start_date: 'Inicio',
    due_date: 'Fecha límite',
    priority: 'Prioridad',
    tags: 'Etiquetas',
    time: 'Tiempo',
  }
  if (labels[col]) return labels[col]
  return fields.find((f) => `cf:${f.id}` === col)?.name ?? col
}

/** Cuántas cosas cambian respecto de la configuración por defecto (para el botón "Guardar"). */
export function sameConfig(a: ViewConfig, b: ViewConfig): boolean {
  return JSON.stringify(a) === JSON.stringify(b)
}

/** Valores que hereda una tarea creada dentro de un grupo. */
export function groupDefaults(
  key: string,
  group: GroupBy,
): { status_id?: number; priority?: Priority; assignees?: number[]; fields?: Record<string, unknown> } {
  if (group === 'status' && key.startsWith('s')) return { status_id: Number(key.slice(1)) }
  if (group === 'priority' && key.startsWith('p')) return { priority: Number(key.slice(1)) as Priority }
  if (group === 'assignee' && key.startsWith('u')) {
    const id = Number(key.slice(1))
    return id ? { assignees: [id] } : {}
  }
  if (group.startsWith('cf:') && key !== 'none') {
    const fieldId = group.slice(3)
    if (key.startsWith('opt_')) return { fields: { [fieldId]: key } }
    try {
      return { fields: { [fieldId]: JSON.parse(key) } }
    } catch {
      return {}
    }
  }
  return {}
}
