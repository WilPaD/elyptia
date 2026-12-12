import { describe, expect, it } from 'vitest'
import { addDays, applyFilters, daysBetween, groupTasks, normalizeConfig, sortTasks, type Ctx } from './viewEngine'
import type { CustomField, Task } from './types'

const field: CustomField = {
  id: 7,
  space_id: 1,
  name: 'Cliente',
  kind: 'select',
  options: [
    { id: 'opt_a', name: 'Acme' },
    { id: 'opt_g', name: 'Globex' },
  ],
  position: 1,
}

const ctx: Ctx = {
  meId: 1,
  today: '2026-12-11',
  statuses: [
    { id: 1, list_id: 1, name: 'Por hacer', color: '#999', position: 1, is_done: false },
    { id: 2, list_id: 1, name: 'Hecho', color: '#0f0', position: 2, is_done: true },
  ],
  fields: [field],
  members: [
    { id: 1, username: 'yo', name: 'Yo', role: 'owner' },
    { id: 2, username: 'ana', name: 'Ana', role: 'editor' },
  ],
}

let seq = 0
function task(over: Partial<Task> = {}): Task {
  seq++
  return {
    id: seq,
    list_id: 1,
    list_name: 'L',
    space_id: 1,
    parent_id: null,
    status_id: 1,
    status_name: 'Por hacer',
    status_color: '#999',
    is_done: false,
    title: `T${seq}`,
    description: '',
    priority: 0,
    start_date: null,
    due_date: null,
    recurrence: null,
    tags: [],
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

const me = { id: 1, username: 'yo', name: 'Yo' }
const ana = { id: 2, username: 'ana', name: 'Ana' }

describe('fechas', () => {
  it('suma días cruzando meses y años', () => {
    expect(addDays('2026-12-30', 3)).toBe('2027-01-02')
    expect(addDays('2026-03-01', -1)).toBe('2026-02-28')
    expect(daysBetween('2026-12-11', '2026-12-25')).toBe(14)
  })
})

describe('filtros', () => {
  const tasks = [
    task({ title: 'vencida', due_date: '2026-12-01', assignees: [me], priority: 1, tags: ['rust'] }),
    task({ title: 'hoy', due_date: '2026-12-11', assignees: [ana], fields: { '7': 'opt_a' } }),
    task({ title: 'semana', due_date: '2026-12-15', priority: 2 }),
    task({ title: 'hecha', due_date: '2026-12-01', status_id: 2, is_done: true, assignees: [me] }),
    task({ title: 'sin fecha', tags: ['Rust'] }),
  ]
  const run = (filters: object[], extra: object = {}) =>
    applyFilters(tasks, { ...normalizeConfig({ filters: filters as never, ...extra }, 'list') }, ctx).map((t) => t.title)

  it('por fecha', () => {
    expect(run([{ field: 'due', op: 'overdue' }])).toEqual(['vencida'])
    expect(run([{ field: 'due', op: 'today' }])).toEqual(['hoy'])
    expect(run([{ field: 'due', op: 'next_7' }])).toEqual(['hoy', 'semana'])
    expect(run([{ field: 'due', op: 'no_date' }])).toEqual(['sin fecha'])
    expect(run([{ field: 'due', op: 'before', value: '2026-12-11' }])).toEqual(['vencida', 'hecha'])
  })

  it('por responsable, con "me"', () => {
    expect(run([{ field: 'assignee', op: 'is', value: ['me'] }])).toEqual(['vencida', 'hecha'])
    expect(run([{ field: 'assignee', op: 'empty' }])).toEqual(['semana', 'sin fecha'])
    expect(run([{ field: 'assignee', op: 'is_not', value: [2] }])).toEqual(['vencida', 'semana', 'hecha', 'sin fecha'])
  })

  it('por prioridad, etiqueta y campo', () => {
    expect(run([{ field: 'priority', op: 'is', value: [1, 2] }])).toEqual(['vencida', 'semana'])
    expect(run([{ field: 'tag', op: 'has', value: 'RUST' }])).toEqual(['vencida', 'sin fecha'])
    expect(run([{ field: 'cf:7', op: 'is', value: 'opt_a' }])).toEqual(['hoy'])
    expect(run([{ field: 'cf:7', op: 'empty' }])).toHaveLength(4)
  })

  it('combina con "todas" o "cualquiera" y oculta cerradas', () => {
    const f = [
      { field: 'priority', op: 'is', value: [1] },
      { field: 'due', op: 'today' },
    ]
    expect(run(f)).toEqual([])
    expect(run(f, { match: 'any' })).toEqual(['vencida', 'hoy'])
    expect(run([], { showClosed: false })).not.toContain('hecha')
  })
})

describe('orden', () => {
  const tasks = [
    task({ title: 'b', priority: 0, due_date: '2026-12-20' }),
    task({ title: 'a', priority: 3, due_date: null }),
    task({ title: 'c', priority: 1, due_date: '2026-12-12' }),
  ]
  const titles = (field: string, dir: 'asc' | 'desc' = 'asc') =>
    sortTasks(tasks, { field: field as never, dir }).map((t) => t.title)

  it('por título, prioridad y fecha; vacíos al final', () => {
    expect(titles('title')).toEqual(['a', 'b', 'c'])
    expect(titles('priority')).toEqual(['c', 'a', 'b'])
    expect(titles('due_date')).toEqual(['c', 'b', 'a'])
    expect(titles('due_date', 'desc')).toEqual(['b', 'c', 'a'])
    expect(titles('manual')).toEqual(['b', 'a', 'c'])
  })
})

describe('agrupación', () => {
  const tasks = [
    task({ assignees: [me, ana], priority: 1, due_date: '2026-12-01', fields: { '7': 'opt_g' } }),
    task({ assignees: [], priority: 0, due_date: '2026-12-11' }),
    task({ status_id: 2, is_done: true, assignees: [ana] }),
  ]

  it('por estado (sin cerradas si se ocultan)', () => {
    expect(groupTasks(tasks, 'status', ctx).map((g) => [g.label, g.tasks.length])).toEqual([
      ['Por hacer', 2],
      ['Hecho', 1],
    ])
    expect(groupTasks(tasks, 'status', ctx, false)).toHaveLength(1)
  })

  it('por responsable: una tarea con dos responsables aparece en ambos', () => {
    expect(groupTasks(tasks, 'assignee', ctx).map((g) => [g.label, g.tasks.length])).toEqual([
      ['Yo', 1],
      ['Ana', 2],
      ['Sin asignar', 1],
    ])
  })

  it('por fecha, prioridad y campo de selección', () => {
    const due = groupTasks(tasks, 'due', ctx)
    expect(due.map((g) => g.tasks.length)).toEqual([1, 1, 0, 0, 1])
    expect(groupTasks(tasks, 'priority', ctx)[0]!.tasks).toHaveLength(1)
    expect(groupTasks(tasks, 'cf:7', ctx).map((g) => [g.label, g.tasks.length])).toEqual([
      ['Acme', 0],
      ['Globex', 1],
      ['Sin valor', 2],
    ])
  })
})

describe('normalizeConfig', () => {
  it('rellena lo que falta y fuerza estado en el tablero', () => {
    const c = normalizeConfig({ group: 'priority' }, 'board')
    expect(c.group).toBe('status')
    expect(c.filters).toEqual([])
    expect(normalizeConfig(undefined, 'table').group).toBe('none')
  })
})
