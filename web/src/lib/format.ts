import type { Priority, Recurrence, Status, Task } from './types'

export interface PriorityInfo {
  value: Priority
  label: string
  color: string
}

export const PRIORITIES: readonly PriorityInfo[] = [
  { value: 0, label: 'Sin prioridad', color: '#a1a7b0' },
  { value: 1, label: 'Urgente', color: '#e5484d' },
  { value: 2, label: 'Alta', color: '#f5a524' },
  { value: 3, label: 'Normal', color: '#3b82f6' },
  { value: 4, label: 'Baja', color: '#a1a7b0' },
]

export function priorityInfo(p: number): PriorityInfo {
  return PRIORITIES[p] ?? PRIORITIES[0]!
}

export const PALETTE = [
  '#6d5dfc',
  '#3b82f6',
  '#14b8a6',
  '#ec4899',
  '#e5484d',
  '#f5a524',
  '#22c55e',
  '#64748b',
] as const

/** Color estable para un texto (etiquetas, autores). */
export function colorFor(text: string): string {
  let h = 0
  for (const ch of text) h = (h * 31 + ch.codePointAt(0)!) >>> 0
  return PALETTE[h % PALETTE.length]!
}

export function randomColor(): string {
  return PALETTE[Math.floor(Math.random() * PALETTE.length)]!
}

export function initial(name: string): string {
  return (name.trim()[0] ?? '?').toUpperCase()
}

/** Fecha local de hoy como AAAA-MM-DD. */
export function localToday(now = new Date()): string {
  const m = String(now.getMonth() + 1).padStart(2, '0')
  const d = String(now.getDate()).padStart(2, '0')
  return `${now.getFullYear()}-${m}-${d}`
}

/** "22 dic" (o "22 dic 2027" si no es el año actual). */
export function fmtDate(isoDay: string, now = new Date()): string {
  const [y = 0, m = 1, d = 1] = isoDay.split('-').map(Number)
  const opts: Intl.DateTimeFormatOptions = { day: 'numeric', month: 'short' }
  if (y !== now.getFullYear()) opts.year = 'numeric'
  return new Date(y, m - 1, d).toLocaleDateString('es', opts)
}

export function fmtDateTime(iso: string): string {
  return new Date(iso).toLocaleString('es', { dateStyle: 'medium', timeStyle: 'short' })
}

export type DueState = 'overdue' | 'today' | ''

export function dueState(task: Pick<Task, 'due_date' | 'is_done'>, today = localToday()): DueState {
  if (task.is_done || !task.due_date) return ''
  if (task.due_date < today) return 'overdue'
  if (task.due_date === today) return 'today'
  return ''
}

/** Estado al que pasa una tarea al marcarla como hecha o reabrirla. */
export function statusForDone(statuses: Status[], done: boolean): Status | undefined {
  return done
    ? (statuses.find((s) => s.is_done) ?? statuses[statuses.length - 1])
    : (statuses.find((s) => !s.is_done) ?? statuses[0])
}

export const POSITION_STEP = 1024

/** Posición para colocar un elemento entre dos vecinos (orden fraccionario). */
export function positionBetween(prev?: number, next?: number): number {
  if (prev !== undefined && next !== undefined) return (prev + next) / 2
  if (prev !== undefined) return prev + POSITION_STEP
  if (next !== undefined) return next - POSITION_STEP
  return POSITION_STEP
}

/** "Firefox en Linux" a partir del User-Agent. */
export function describeUserAgent(ua: string): string {
  if (!ua.trim()) return 'Dispositivo desconocido'
  const browser = /Edg\//.test(ua)
    ? 'Edge'
    : /Firefox\//.test(ua)
      ? 'Firefox'
      : /Chrome\//.test(ua)
        ? 'Chrome'
        : /Safari\//.test(ua) || /AppleWebKit/.test(ua)
          ? 'WebKit'
          : (ua.split(/[\s/]/)[0] ?? ua)
  const os = /Android/.test(ua)
    ? 'Android'
    : /iPhone|iPad/.test(ua)
      ? 'iOS'
      : /Mac OS X/.test(ua)
        ? 'macOS'
        : /Windows/.test(ua)
          ? 'Windows'
          : /Linux/.test(ua)
            ? 'Linux'
            : ''
  return os ? `${browser} en ${os}` : browser
}

/** Copia al portapapeles (con alternativa para páginas sin HTTPS). */
export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch {
    const el = document.createElement('textarea')
    el.value = text
    el.style.position = 'fixed'
    el.style.opacity = '0'
    document.body.appendChild(el)
    el.select()
    const ok = document.execCommand('copy')
    el.remove()
    return ok
  }
}

export function parseTags(text: string): string[] {
  return text
    .split(',')
    .map((t) => t.trim())
    .filter(Boolean)
}

/** Parsea una duración escrita a mano y la devuelve en minutos (redondeados).
 * Acepta minutos sueltos («45», «1,5»), horas:minutos («1:30») y formatos con unidades
 * («1h 24m», «1 h 24 min», «1.5h», «24 min»). Devuelve `null` si no se reconoce o es 0. */
export function parseDurationMinutes(input: string): number | null {
  const raw = input.trim().toLowerCase().replace(/\s+/g, ' ')
  if (!raw) return null

  const hm = /^(\d+)\s*:\s*(\d{1,2})$/.exec(raw)
  if (hm) {
    const minutes = Number(hm[1]) * 60 + Number(hm[2])
    return minutes >= 1 ? minutes : null
  }

  const token = /(\d+(?:[.,]\d+)?)\s*(horas?|hrs?|h|minutos?|mins?|m)(?![a-z])/g
  let consumed = 0
  let total = 0
  let count = 0
  for (const m of raw.matchAll(token)) {
    const between = raw.slice(consumed, m.index ?? 0).trim()
    if (between && !/^(y|,|\+)$/.test(between)) return null
    const value = Number(m[1]!.replace(',', '.'))
    const unit = m[2]!.toLowerCase()
    total += unit.startsWith('h') ? value * 60 : value
    consumed = (m.index ?? 0) + m[0].length
    count += 1
  }
  if (count) {
    const tail = raw.slice(consumed).trim()
    if (tail && !/^(y|,|\+)$/.test(tail)) return null
    const minutes = Math.round(total)
    return minutes >= 1 ? minutes : null
  }

  if (!/^\d+(?:[.,]\d+)?$/.test(raw)) return null
  const minutes = Math.round(Number(raw.replace(',', '.')))
  return minutes >= 1 ? minutes : null
}

/** 5400 → "1 h 30 min"; 45 → "45 s". */
export function fmtDuration(seconds: number): string {
  const s = Math.max(0, Math.round(seconds))
  if (s < 60) return `${s} s`
  const h = Math.floor(s / 3600)
  const m = Math.floor((s % 3600) / 60)
  if (!h) return `${m} min`
  return m ? `${h} h ${m} min` : `${h} h`
}

/** Cronómetro "1:05:09". */
export function fmtClock(seconds: number): string {
  const s = Math.max(0, Math.floor(seconds))
  const h = Math.floor(s / 3600)
  const m = String(Math.floor((s % 3600) / 60)).padStart(2, '0')
  const sec = String(s % 60).padStart(2, '0')
  return `${h}:${m}:${sec}`
}

const FREQ_LABEL: Record<Recurrence['freq'], [string, string]> = {
  daily: ['Cada día', 'días'],
  weekly: ['Cada semana', 'semanas'],
  monthly: ['Cada mes', 'meses'],
  yearly: ['Cada año', 'años'],
}

export function recurrenceLabel(r: Recurrence | null | undefined): string {
  if (!r) return 'No se repite'
  const [one, many] = FREQ_LABEL[r.freq]
  const base = r.interval > 1 ? `Cada ${r.interval} ${many}` : one
  return r.mode === 'copy' ? `${base} (crea una copia)` : base
}
