// Catálogo de widgets de los paneles.
import type { Widget } from './types'

export interface WidgetInfo {
  type: Widget['type']
  title: string
  /** Ocupa todo el ancho. */
  wide?: boolean
}

export const WIDGETS: readonly WidgetInfo[] = [
  { type: 'totals', title: 'Resumen', wide: true },
  { type: 'by_status', title: 'Por estado' },
  { type: 'by_priority', title: 'Abiertas por prioridad' },
  { type: 'by_assignee', title: 'Abiertas por responsable' },
  { type: 'by_list', title: 'Abiertas por lista' },
  { type: 'completed_per_week', title: 'Completadas por semana' },
  { type: 'time_by_task', title: 'Tiempo por tarea' },
  { type: 'overdue', title: 'Vencidas' },
  { type: 'sprint', title: 'Sprint' },
]

export function widgetInfo(type: Widget['type']): WidgetInfo {
  return WIDGETS.find((w) => w.type === type) ?? { type, title: type }
}

/** Panel inicial de un espacio. */
export const DEFAULT_WIDGETS: Widget[] = [
  { type: 'totals' },
  { type: 'by_status' },
  { type: 'by_priority' },
  { type: 'completed_per_week' },
  { type: 'overdue' },
]
