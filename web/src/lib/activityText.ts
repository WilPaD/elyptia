// Frases legibles para el registro de actividad.

import { fmtDate, priorityInfo, recurrenceLabel } from './format'
import type { Activity, Recurrence } from './types'

interface Change {
  field: string
  from?: unknown
  to?: unknown
  name?: string
}

const FIELD_NAMES: Record<string, string> = {
  title: 'el título',
  status: 'el estado',
  priority: 'la prioridad',
  start_date: 'la fecha de inicio',
  due_date: 'la fecha límite',
  tags: 'las etiquetas',
  recurrence: 'la repetición',
  list: 'la lista',
  assignees: 'los responsables',
  description: 'la descripción',
  points: 'los puntos',
  sprint: 'el sprint',
}

function show(field: string, v: unknown): string {
  if (v === null || v === undefined || (Array.isArray(v) && v.length === 0) || v === '') return 'nada'
  switch (field) {
    case 'priority':
      return priorityInfo(Number(v)).label
    case 'start_date':
    case 'due_date':
      return fmtDate(String(v))
    case 'recurrence':
      return recurrenceLabel(v as Recurrence)
    case 'tags':
    case 'assignees':
      return (v as string[]).join(', ')
  }
  return `«${String(v)}»`
}

export function describeChange(c: Change): string {
  if (c.field === 'description') return 'editó la descripción'
  if (c.field === 'custom') return `cambió «${c.name}»`
  if (c.field === 'status') return `movió de ${show('status', c.from)} a ${show('status', c.to)}`
  if (c.field === 'list') return `movió a la lista ${show('list', c.to)}`
  const name = FIELD_NAMES[c.field] ?? c.field
  if (c.to === null || c.to === undefined || (Array.isArray(c.to) && !c.to.length)) return `quitó ${name}`
  if (c.from === null || c.from === undefined || (Array.isArray(c.from) && !c.from.length)) {
    return `puso ${name}: ${show(c.field, c.to)}`
  }
  return `cambió ${name} de ${show(c.field, c.from)} a ${show(c.field, c.to)}`
}

/** Frase sin sujeto: "completó la tarea", "comentó: …". */
export function describeActivity(a: Pick<Activity, 'kind' | 'data'>): string {
  const d = a.data ?? {}
  switch (a.kind) {
    case 'task_created':
      return d.list ? `creó la tarea en ${String(d.list)}` : 'creó la tarea'
    case 'task_completed':
      return 'completó la tarea'
    case 'task_deleted':
      return 'eliminó la tarea'
    case 'task_recurred':
      return `completó la tarea; se repetirá el ${fmtDate(String(d.next_due))}`
    case 'task_recurred_copy':
      return `completó la tarea y creó la siguiente, que vence el ${fmtDate(String(d.next_due))}`
    case 'comment_added':
      return `comentó: «${String(d.body ?? '')}»`
    case 'dependency_added':
      return `la hizo esperar a «${String(d.title ?? '')}»`
    case 'dependency_removed':
      return `quitó la espera a «${String(d.title ?? '')}»`
    case 'reminder':
      return d.note ? `te recuerda: «${String(d.note)}»` : 'te recuerda esta tarea'
    case 'task_updated': {
      const changes = (d.changes as Change[] | undefined) ?? []
      return changes.map(describeChange).join(', ') || 'actualizó la tarea'
    }
  }
  return a.kind
}
