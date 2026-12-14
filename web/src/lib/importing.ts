// Textos y cálculos de las pantallas de importar y exportar.
import type { ClickUpPreview, CsvRole } from './types'

export const ROLE_LABELS: Record<CsvRole, string> = {
  title: 'Título',
  description: 'Descripción',
  status: 'Estado',
  done: 'Terminada',
  priority: 'Prioridad',
  due: 'Vencimiento',
  start: 'Inicio',
  tags: 'Etiquetas',
  assignees: 'Responsables',
  list: 'Lista',
  folder: 'Carpeta',
  points: 'Puntos',
  sprint: 'Sprint',
  id: 'Id (para subtareas)',
  parent: 'Tarea padre',
  created: 'Fecha de creación',
  completed: 'Fecha de finalización',
  time_spent: 'Tiempo registrado',
  comments: 'Comentarios',
  field: 'Campo',
  ignored: 'No se importa',
}

const COUNT_NAMES: [string, string, string][] = [
  ['tasks', 'tarea', 'tareas'],
  ['docs', 'doc', 'docs'],
  ['comments', 'comentario', 'comentarios'],
  ['lists', 'lista', 'listas'],
  ['folders', 'carpeta', 'carpetas'],
  ['custom_fields', 'campo', 'campos'],
  ['sprints', 'sprint', 'sprints'],
  ['time_entries', 'registro de tiempo', 'registros de tiempo'],
  ['automations', 'automatización', 'automatizaciones'],
  ['views', 'vista', 'vistas'],
  ['dashboards', 'panel', 'paneles'],
  ['templates', 'plantilla', 'plantillas'],
]

/** «12 tareas, 3 docs y 1 lista» a partir de los recuentos de una importación. */
export function describeCounts(counts: Record<string, number>): string {
  const parts = COUNT_NAMES.filter(([k]) => (counts[k] ?? 0) > 0).map(([k, one, many]) => {
    const n = counts[k]!
    return `${n} ${n === 1 ? one : many}`
  })
  if (!parts.length) return 'nada'
  if (parts.length === 1) return parts[0]!
  return `${parts.slice(0, -1).join(', ')} y ${parts[parts.length - 1]}`
}

/**
 * Minutos aproximados para importar de ClickUp (100 peticiones por minuto): por cada lista, sus
 * estados y una página por cada 100 tareas; con comentarios, una petición más por tarea.
 */
export function clickupMinutes(spaces: ClickUpPreview['teams'][number]['spaces'], comments: boolean, docs: boolean): number {
  let calls = 2
  for (const s of spaces) {
    calls += 3 + s.lists * 2 + Math.ceil(s.tasks / 100)
    if (comments) calls += s.tasks
  }
  if (docs) calls += 10
  return Math.max(1, Math.ceil(calls / 100))
}

/** ¿Es un export de Elyptia? (si no, se trata como CSV) */
export function looksLikeElyptiaExport(text: string): boolean {
  return /^\s*\{[\s\S]*"format"\s*:\s*"(elyptia|orbita)-export"/.test(text.slice(0, 2000))
}
