// Lógica del diagrama de Gantt (funciones puras).

import type { Task } from './types'
import { addDays, daysBetween } from './viewEngine'

export interface Bar {
  start: string
  end: string
}

/** Intervalo de una tarea: de inicio a vencimiento (o un día si solo tiene uno de los dos). */
export function barOf(t: Pick<Task, 'start_date' | 'due_date'>): Bar | null {
  const start = t.start_date ?? t.due_date
  const end = t.due_date ?? t.start_date
  if (!start || !end) return null
  return start <= end ? { start, end } : { start: end, end: start }
}

/** Días visibles: de una semana antes de lo más temprano a dos después de lo más tardío (mín. 6 semanas). */
export function visibleRange(tasks: Pick<Task, 'start_date' | 'due_date'>[], today: string): Bar {
  let start = today
  let end = today
  for (const t of tasks) {
    const b = barOf(t)
    if (!b) continue
    if (b.start < start) start = b.start
    if (b.end > end) end = b.end
  }
  start = addDays(start, -7)
  end = addDays(end, 14)
  if (daysBetween(start, end) < 41) end = addDays(start, 41)
  return { start, end }
}

export type DragMode = 'move' | 'start' | 'end'

/** Ancho mínimo (px) para dibujar la etiqueta dentro de la barra. */
export const GANTT_LABEL_MIN_WIDTH = 96
/** Hueco mínimo (px) a un lado para sacar la etiqueta fuera de una barra corta. */
export const GANTT_LABEL_ROOM = 120
export type GanttLabelPlacement = 'inside' | 'right' | 'left' | 'none'

/** Dónde colocar el título de una barra: dentro si cabe; si no, a un lado con hueco. */
export function labelPlacement(barWidth: number, barLeft: number, timelineWidth: number): GanttLabelPlacement {
  if (barWidth >= GANTT_LABEL_MIN_WIDTH) return 'inside'
  if (timelineWidth - (barLeft + barWidth) >= GANTT_LABEL_ROOM) return 'right'
  if (barLeft >= GANTT_LABEL_ROOM) return 'left'
  return 'none'
}

/**
 * Nuevas fechas tras arrastrar `delta` días.
 * - move: desplaza el intervalo entero.
 * - start / end: cambia un extremo sin cruzar el otro.
 * Si la tarea solo tenía vencimiento, mover el inicio lo crea.
 */
export function dragDates(t: Pick<Task, 'start_date' | 'due_date'>, mode: DragMode, delta: number): { start_date: string | null; due_date: string | null } {
  const b = barOf(t)
  if (!b || delta === 0) return { start_date: t.start_date, due_date: t.due_date }
  switch (mode) {
    case 'move':
      return {
        start_date: t.start_date ? addDays(t.start_date, delta) : null,
        due_date: addDays(b.end, delta),
      }
    case 'start': {
      const start = addDays(b.start, delta)
      return { start_date: start > b.end ? b.end : start, due_date: b.end }
    }
    case 'end': {
      const end = addDays(b.end, delta)
      return { start_date: t.start_date, due_date: end < b.start ? b.start : end }
    }
  }
}
