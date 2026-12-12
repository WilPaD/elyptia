// Datos de prueba compartidos por los tests.
import type { Task } from '@/lib/types'

let seq = 0

export function makeTask(over: Partial<Task> = {}): Task {
  seq++
  return {
    id: seq,
    list_id: 1,
    list_name: 'Tareas',
    space_id: 1,
    parent_id: null,
    status_id: 1,
    status_name: 'Por hacer',
    status_color: '#94a3b8',
    is_done: false,
    title: `T${seq}`,
    description: '',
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
    position: seq * 1024,
    subtask_count: 0,
    blocked: false,
    time_spent: 0,
    created_at: '2026-12-01T00:00:00Z',
    updated_at: '2026-12-01T00:00:00Z',
    created_by_name: null,
    updated_by_name: null,
    created_via: null,
    updated_via: null,
    ...over,
  }
}
