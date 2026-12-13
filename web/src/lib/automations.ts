// Catálogo de disparadores, condiciones y acciones de las automatizaciones, y su descripción en texto.

import { priorityInfo } from './format'
import type { Automation, SpaceTree } from './types'

export type Trigger = Automation['trigger']
export type Condition = Automation['conditions'][number]
export type Action = Automation['actions'][number]

export const EVENTS: { value: string; label: string; to?: 'status' | 'priority'; time?: boolean }[] = [
  { value: 'task_created', label: 'Se crea una tarea' },
  { value: 'status_changed', label: 'Cambia el estado', to: 'status' },
  { value: 'task_completed', label: 'Se completa una tarea' },
  { value: 'priority_changed', label: 'Cambia la prioridad', to: 'priority' },
  { value: 'assignee_added', label: 'Se asigna a alguien' },
  { value: 'comment_added', label: 'Se añade un comentario' },
  { value: 'due_date_arrives', label: 'Se acerca o llega la fecha límite', time: true },
  { value: 'schedule', label: 'En una fecha u hora (programada)', time: true },
]

export const WEEKDAYS = ['lunes', 'martes', 'miércoles', 'jueves', 'viernes', 'sábado', 'domingo']

/** Disparador por defecto al elegir un evento. */
export function blankTrigger(event: string): Trigger {
  if (event === 'due_date_arrives') return { event, days_before: 0, at: '09:00' }
  if (event === 'schedule') return { event, every: 'week', weekdays: [1], at: '09:00' }
  return { event }
}

export const isTimeEvent = (event: string) => event === 'due_date_arrives' || event === 'schedule'

export const CONDITION_FIELDS: { value: string; label: string }[] = [
  { value: 'priority', label: 'Prioridad' },
  { value: 'status', label: 'Estado' },
  { value: 'tag', label: 'Etiqueta' },
  { value: 'assignee', label: 'Responsable' },
  { value: 'due', label: 'Vencimiento' },
]

export const OPS: Record<string, { value: string; label: string }[]> = {
  default: [
    { value: 'is', label: 'es' },
    { value: 'is_not', label: 'no es' },
  ],
  tag: [
    { value: 'is', label: 'incluye' },
    { value: 'is_not', label: 'no incluye' },
  ],
  assignee: [
    { value: 'is', label: 'incluye a' },
    { value: 'is_not', label: 'no incluye a' },
    { value: 'empty', label: 'está vacío' },
    { value: 'not_empty', label: 'no está vacío' },
  ],
  due: [
    { value: 'empty', label: 'está vacío' },
    { value: 'not_empty', label: 'tiene fecha' },
  ],
  custom: [
    { value: 'is', label: 'es' },
    { value: 'is_not', label: 'no es' },
    { value: 'empty', label: 'está vacío' },
    { value: 'not_empty', label: 'no está vacío' },
  ],
}

export function opsFor(field: string) {
  if (field.startsWith('cf:')) return OPS.custom!
  return OPS[field] ?? OPS.default!
}

/** El operador no necesita valor. */
export const needsValue = (op: string) => op !== 'empty' && op !== 'not_empty'

export const ACTIONS: { value: string; label: string; blank: () => Action }[] = [
  { value: 'set_status', label: 'Cambiar el estado a', blank: () => ({ type: 'set_status', status: '' }) },
  { value: 'set_priority', label: 'Poner prioridad', blank: () => ({ type: 'set_priority', priority: 1 }) },
  { value: 'add_assignee', label: 'Asignar a', blank: () => ({ type: 'add_assignee', user: 'me' }) },
  { value: 'add_tag', label: 'Añadir la etiqueta', blank: () => ({ type: 'add_tag', tag: '' }) },
  { value: 'set_due_in_days', label: 'Vencimiento dentro de', blank: () => ({ type: 'set_due_in_days', days: 3 }) },
  { value: 'move_to_list', label: 'Mover a la lista', blank: () => ({ type: 'move_to_list', list_id: null }) },
  { value: 'add_comment', label: 'Comentar', blank: () => ({ type: 'add_comment', body: '' }) },
  { value: 'create_subtask', label: 'Crear la subtarea', blank: () => ({ type: 'create_subtask', title: '' }) },
  { value: 'set_field', label: 'Rellenar el campo', blank: () => ({ type: 'set_field', field: '', value: '' }) },
  { value: 'create_task', label: 'Crear la tarea', blank: () => ({ type: 'create_task', title: '', due_in_days: 0 }) },
]

const q = (v: unknown) => `«${String(v ?? '')}»`

function userName(space: SpaceTree | null, who: unknown): string {
  if (who === 'me' || who === undefined) return 'quien lo provoca'
  const m = space?.members.find((x) => x.username === who || x.id === who)
  return m?.name ?? String(who)
}

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`

function listJoin(items: string[]): string {
  return items.length <= 1 ? (items[0] ?? '') : `${items.slice(0, -1).join(', ')} y ${items.at(-1)}`
}

export function describeTrigger(t: Trigger): string {
  const at = `a las ${t.at ?? '09:00'}`
  if (t.event === 'due_date_arrives') {
    const d = Number(t.days_before ?? 0)
    if (d === 0) return `Llega la fecha límite (${at})`
    if (d > 0) return `${d === 1 ? 'Falta' : 'Faltan'} ${plural(d, 'día', 'días')} para la fecha límite (${at})`
    return `${d === -1 ? 'Pasó' : 'Pasaron'} ${plural(-d, 'día', 'días')} de la fecha límite (${at})`
  }
  if (t.event === 'schedule') {
    switch (t.every) {
      case 'day':
        return `Cada día ${at}`
      case 'week': {
        const days = [...(t.weekdays ?? [])].sort().map((d) => WEEKDAYS[d - 1]!)
        return days.length === 7 ? `Cada día ${at}` : `Cada ${listJoin(days)} ${at}`
      }
      case 'month':
        return `El día ${t.day_of_month ?? 1} de cada mes ${at}`
      case 'once':
        return `El ${t.date ? new Date(`${t.date}T12:00:00`).toLocaleDateString('es', { day: 'numeric', month: 'long', year: 'numeric' }) : '…'} ${at}`
    }
  }
  const ev = EVENTS.find((e) => e.value === t.event)
  let s = ev?.label ?? t.event
  if (t.to !== undefined && t.to !== null && t.to !== '') {
    s += ev?.to === 'priority' ? ` a ${priorityInfo(Number(t.to)).label.toLowerCase()}` : ` a ${q(t.to)}`
  }
  return s
}

export function describeCondition(c: Condition, space: SpaceTree | null = null): string {
  const field = c.field.startsWith('cf:') ? `el campo ${q(c.field.slice(3))}` : (CONDITION_FIELDS.find((f) => f.value === c.field)?.label.toLowerCase() ?? c.field)
  const op = opsFor(c.field).find((o) => o.value === c.op)?.label ?? c.op
  if (!needsValue(c.op)) return `${field} ${op}`
  let value: string
  if (c.field === 'priority') value = priorityInfo(Number(c.value)).label.toLowerCase()
  else if (c.field === 'assignee') value = c.value === 'me' ? 'mí' : userName(space, c.value)
  else value = q(c.value)
  return `${field} ${op} ${value}`
}

export function describeAction(a: Action, space: SpaceTree | null = null): string {
  switch (a.type) {
    case 'set_status':
      return `cambiar el estado a ${q(a.status)}`
    case 'set_priority':
      return `poner prioridad ${priorityInfo(Number(a.priority)).label.toLowerCase()}`
    case 'add_assignee':
      return `asignar a ${userName(space, a.user)}`
    case 'add_tag':
      return `añadir la etiqueta ${q(a.tag)}`
    case 'set_due_in_days': {
      const d = Number(a.days ?? 0)
      return d === 0 ? 'vencer hoy' : `vencer dentro de ${d} ${Math.abs(d) === 1 ? 'día' : 'días'}`
    }
    case 'move_to_list':
      return `mover a ${q(space?.lists.find((l) => l.id === a.list_id)?.name ?? `lista ${String(a.list_id)}`)}`
    case 'add_comment':
      return `comentar ${q(a.body)}`
    case 'create_subtask':
      return `crear la subtarea ${q(a.title)}`
    case 'set_field':
      return `poner ${q(a.field)} = ${q(a.value)}`
    case 'create_task': {
      const d = a.due_in_days
      const due = d === undefined || d === null || d === '' ? '' : Number(d) === 0 ? ' que vence ese día' : ` que vence en ${plural(Number(d), 'día', 'días')}`
      return `crear la tarea ${q(a.title)}${due}`
    }
    default:
      return a.type
  }
}

/** «Cuando cambia el estado a «Hecho», si prioridad es urgente: comentar «…».» */
export function describeAutomation(a: Pick<Automation, 'trigger' | 'conditions' | 'actions'>, space: SpaceTree | null = null): string {
  const when = describeTrigger(a.trigger)
  const conds = a.conditions.map((c) => describeCondition(c, space))
  const acts = a.actions.map((x) => describeAction(x, space))
  if (a.trigger.event === 'schedule') {
    // Programada: crea tareas y/o cambia las abiertas que cumplan las condiciones.
    const create = a.actions.filter((x) => x.type === 'create_task').map((x) => describeAction(x, space))
    const onTasks = a.actions.filter((x) => x.type !== 'create_task').map((x) => describeAction(x, space))
    const parts = [...create]
    if (onTasks.length) parts.push(`a las tareas abiertas${conds.length ? ` en las que ${conds.join(' y ')}` : ''}: ${onTasks.join(', ')}`)
    return `${when}: ${parts.join('; ')}.`
  }
  return `Cuando ${when.charAt(0).toLowerCase()}${when.slice(1)}${conds.length ? `, si ${conds.join(' y ')}` : ''}: ${acts.join(', ')}.`
}

/** Comprueba en el cliente lo mínimo para no enviar reglas incompletas. Devuelve el error o null. */
export function validateRule(r: { name: string; trigger: Trigger; conditions: Condition[]; actions: Action[] }): string | null {
  if (!r.name.trim()) return 'Ponle un nombre.'
  if (!r.actions.length) return 'Añade al menos una acción.'
  const t = r.trigger
  if (isTimeEvent(t.event) && !/^\d{1,2}:\d{2}$/.test(t.at ?? '')) return 'Indica la hora.'
  if (t.event === 'schedule') {
    if (t.every === 'week' && !t.weekdays?.length) return 'Elige al menos un día de la semana.'
    if (t.every === 'once' && !t.date) return 'Elige la fecha.'
    if (r.actions.some((a) => a.type !== 'create_task') && !r.conditions.length) {
      return 'Una programada que cambia tareas necesita al menos una condición (si no, cambiaría todas).'
    }
  }
  for (const c of r.conditions) {
    if (needsValue(c.op) && (c.value === undefined || c.value === null || c.value === '')) return 'Completa el valor de las condiciones.'
  }
  for (const a of r.actions) {
    const required: Record<string, string> = {
      set_status: 'status',
      add_tag: 'tag',
      move_to_list: 'list_id',
      add_comment: 'body',
      create_subtask: 'title',
      set_field: 'field',
      create_task: 'title',
    }
    const key = required[a.type]
    if (key && (a[key] === undefined || a[key] === null || a[key] === '')) return `Completa la acción «${describeAction(a)}».`
  }
  return null
}
