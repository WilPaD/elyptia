// Catálogo de widgets de los paneles.
import type { StatsQuery, Widget } from './types'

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

/** Rango que admite cada tipo: semanas (completadas) o días (tiempo registrado). */
export const RANGE_OF: Partial<Record<Widget['type'], 'weeks' | 'days'>> = {
  completed_per_week: 'weeks',
  time_by_task: 'days',
  totals: 'days',
}

/** ¿Tiene filtros propios? (entonces pide sus propias estadísticas) */
export const hasOwnFilters = (w: Widget) =>
  (w.list_id !== undefined && w.list_id !== null) || !!w.assignee || !!w.tag?.trim() || w.priority !== undefined || !!w.weeks || !!w.days

/** Consulta de estadísticas de un widget (con la lista del panel si no tiene la suya). */
export function widgetQuery(w: Widget, panelList: number | null): StatsQuery {
  const q: StatsQuery = {}
  const list = w.list_id ?? panelList
  if (list !== null && list !== undefined) q.list_id = list
  if (w.assignee) q.assignee = w.assignee
  if (w.tag?.trim()) q.tag = w.tag.trim()
  if (w.priority !== undefined) q.priority = w.priority
  if (w.weeks) q.weeks = w.weeks
  if (w.days) q.days = w.days
  return q
}

/** Clase de tamaño: `sm` una columna, `md` dos, `lg` todo el ancho. */
export function sizeClass(w: Widget): string {
  const size = w.size ?? (widgetInfo(w.type).wide ? 'lg' : 'sm')
  return `size-${size}`
}

/** Panel inicial de un espacio. */
export const DEFAULT_WIDGETS: Widget[] = [
  { type: 'totals' },
  { type: 'by_status' },
  { type: 'by_priority' },
  { type: 'completed_per_week' },
  { type: 'overdue' },
]
