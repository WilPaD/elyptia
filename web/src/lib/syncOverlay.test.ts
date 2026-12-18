import { describe, expect, it } from 'vitest'
import { makeTask } from '@/test/factories'
import {
  hasTempRef,
  overlayCollection,
  overlayDetail,
  overlayTaskDetail,
  overlayTaskList,
  overlayTimer,
  overlayTree,
  remapOp,
  remapPath,
  type OverlayCtx,
  type PendingOp,
} from './syncOverlay'
import type { SpaceTree, TaskDetail } from './types'

const tree = [
  {
    id: 1, name: 'Personal', color: '#000', position: 1, agent_instructions: '', role: 'owner', folders: [], fields: [],
    members: [{ id: 7, username: 'yo', name: 'Yo', role: 'owner' }],
    lists: [{
      id: 1, space_id: 1, name: 'Tareas', position: 1, folder_id: null,
      statuses: [
        { id: 10, list_id: 1, name: 'Por hacer', color: '#999', position: 1, is_done: false },
        { id: 12, list_id: 1, name: 'Hecho', color: '#0f0', position: 3, is_done: true },
      ],
    }],
  },
] as unknown as SpaceTree[]
const ctx: OverlayCtx = { tree, me: { id: 7, username: 'yo', name: 'Yo' } }
const op = (o: Partial<PendingOp>): PendingOp => ({ at: 1_765_000_000_000, method: 'PATCH', path: '/tasks/1', label: 'x', ...o })

describe('overlayTaskList', () => {
  const tasks = [makeTask({ id: 1, title: 'Uno', status_id: 10 }), makeTask({ id: 2, title: 'Dos' })]

  it('aplica cambios, borrados y creaciones pendientes', () => {
    const out = overlayTaskList('list_id=1&top_level=true', tasks, [
      op({ body: { title: 'Uno bis', status_id: 12, assignees: [7] } }),
      op({ method: 'DELETE', path: '/tasks/2' }),
      op({ method: 'POST', path: '/tasks', temp: -5, body: { list_id: 1, title: 'Nueva', priority: 1 } }),
      op({ method: 'POST', path: '/tasks', temp: -6, body: { parent_id: 1, title: 'Sub' } }),
    ], ctx)
    expect(out.map((t) => t.title)).toEqual(['Uno bis', 'Nueva'])
    expect(out[0]).toMatchObject({ status_name: 'Hecho', is_done: true, subtask_count: 1 })
    expect(out[0]!.assignees).toEqual([{ id: 7, username: 'yo', name: 'Yo' }])
    expect(out[1]).toMatchObject({ id: -5, list_name: 'Tareas', status_name: 'Por hacer', priority: 1 })
  })

  it('respeta los filtros de la consulta', () => {
    const create = op({ method: 'POST', path: '/tasks', temp: -5, body: { list_id: 1, title: 'Comprar pan' } })
    expect(overlayTaskList('list_id=2', [], [create], ctx)).toEqual([])
    expect(overlayTaskList('q=pan', [], [create], ctx)).toHaveLength(1)
    expect(overlayTaskList('q=leche', [], [create], ctx)).toHaveLength(0)
  })
})

describe('overlayTaskDetail', () => {
  it('construye el detalle de una tarea creada sin conexión, con su comentario', () => {
    const d = overlayTaskDetail(-5, null, [
      op({ method: 'POST', path: '/tasks', temp: -5, body: { list_id: 1, title: 'Nueva' } }),
      op({ method: 'POST', path: '/tasks/-5/comments', temp: -9, body: { body: 'Hola' } }),
    ], ctx)!
    expect(d.title).toBe('Nueva')
    expect(d.statuses).toHaveLength(2)
    expect(d.comments[0]).toMatchObject({ author: 'Yo', body: 'Hola', task_id: -5 })
  })

  it('edita y borra comentarios pendientes', () => {
    const base = {
      ...makeTask({ id: 1, title: 'Uno' }),
      subtasks: [],
      comments: [
        { id: 4, task_id: 1, author: 'Yo', user_id: 7, via: null, body: 'Antes', created_at: '2026-12-01T10:00:00.000Z', edited_at: null },
        { id: 5, task_id: 1, author: 'Yo', user_id: 7, via: null, body: 'Se borra', created_at: '2026-12-01T11:00:00.000Z', edited_at: null },
      ],
      statuses: [],
      blocked_by: [],
      blocking: [],
      time_entries: [],
      activity: [],
      mentioned_in: [],
      reminders: [],
    } as TaskDetail
    const d = overlayTaskDetail(1, base, [
      op({ method: 'PATCH', path: '/tasks/1/comments/4', body: { body: 'Después' } }),
      op({ method: 'DELETE', path: '/tasks/1/comments/5' }),
    ], ctx)!
    expect(d.comments).toHaveLength(1)
    expect(d.comments[0]).toMatchObject({ id: 4, body: 'Después' })
    expect(d.comments[0]!.edited_at).toBeTruthy()
  })

  it('aplica cambios a la tarea y a sus subtareas', () => {
    const base = { ...makeTask({ id: 1, title: 'Uno' }), subtasks: [makeTask({ id: 3, title: 'Sub' })], comments: [], statuses: [], blocked_by: [], blocking: [], time_entries: [], activity: [], mentioned_in: [], reminders: [] } as TaskDetail
    const d = overlayTaskDetail(1, base, [op({ body: { due_date: '2026-12-20' } }), op({ path: '/tasks/3', body: { title: 'Sub bis' } })], ctx)!
    expect(d.due_date).toBe('2026-12-20')
    expect(d.subtasks[0]!.title).toBe('Sub bis')
  })
})

const T = -17650000000001
const T2 = -17650000000002

it('remapOp cambia ids provisionales por los reales (ruta, consulta, cuerpo y claves)', () => {
  const o = remapOp(op({ method: 'POST', path: `/tasks/${T}/comments`, body: { body: 'x' } }), { [T]: 42 })
  expect(o.path).toBe('/tasks/42/comments')
  expect(remapOp(op({ method: 'POST', path: '/tasks', body: { parent_id: T } }), { [T]: 42 }).body!.parent_id).toBe(42)
  const deep = remapOp(op({ method: 'PATCH', path: `/lists/${T2}`, body: { list_id: T, fields: { [String(T)]: 3 }, ids: [T, 5], level: -2 } }), { [T]: 42, [T2]: 7 })
  expect(deep.path).toBe('/lists/7')
  expect(deep.body).toEqual({ list_id: 42, fields: { '42': 3 }, ids: [42, 5], level: -2 })
  expect(remapPath(`/tasks?list_id=${T}&top_level=true`, { [T]: 9 })).toBe('/tasks?list_id=9&top_level=true')
  expect(hasTempRef(`/tasks?list_id=${T}`)).toBe(true)
  expect(hasTempRef('/tasks?list_id=3')).toBe(false)
})

describe('overlayTree', () => {
  const me = { id: 7, username: 'yo', name: 'Yo' }
  it('añade espacios, carpetas, listas con sus estados y campos; aplica cambios y borrados', () => {
    const ops: PendingOp[] = [
      op({ method: 'POST', path: '/spaces', body: { name: 'Viaje' }, temp: T }),
      op({ method: 'POST', path: '/folders', body: { space_id: T, name: 'Reservas' }, temp: T - 10 }),
      op({ method: 'POST', path: '/lists', body: { space_id: T, name: 'Hoteles', folder_id: T - 10 }, temp: T2, extra: { statuses: [T2 - 1, T2 - 2, T2 - 3] } }),
      op({ method: 'POST', path: `/lists/${T2}/statuses`, body: { name: 'Pagado', is_done: true }, temp: T2 - 4 }),
      op({ method: 'PATCH', path: `/statuses/${T2 - 2}`, body: { name: 'Buscando' } }),
      op({ method: 'POST', path: `/spaces/${T}/fields`, body: { name: 'Precio', kind: 'number' }, temp: T2 - 5 }),
      op({ method: 'PATCH', path: '/lists/1', body: { name: 'Renombrada' } }),
      op({ method: 'DELETE', path: '/folders/99' }),
    ]
    const out = overlayTree([{ ...tree[0]!, folders: [{ id: 99, space_id: 1, name: 'Vieja', position: 1, created_at: '' }] }], ops, me)
    const viaje = out.find((s) => s.id === T)!
    expect(viaje.members[0]!.id).toBe(7)
    expect(viaje.folders[0]!.name).toBe('Reservas')
    const hoteles = viaje.lists[0]!
    expect(hoteles.folder_id).toBe(T - 10)
    expect(hoteles.statuses.map((s) => [s.id, s.name, s.is_done])).toEqual([
      [T2 - 1, 'Por hacer', false],
      [T2 - 2, 'Buscando', false],
      [T2 - 3, 'Hecho', true],
      [T2 - 4, 'Pagado', true],
    ])
    expect(viaje.fields[0]!.kind).toBe('number')
    expect(out[0]!.lists[0]!.name).toBe('Renombrada')
    expect(out[0]!.folders).toEqual([])
  })

  it('una tarea en una lista nueva conoce sus estados', () => {
    const ops: PendingOp[] = [
      op({ method: 'POST', path: '/lists', body: { space_id: 1, name: 'Nueva' }, temp: T, extra: { statuses: [T - 1, T - 2, T - 3] } }),
      op({ method: 'POST', path: '/tasks', body: { list_id: T, title: 'Primera' }, temp: T2 }),
      op({ method: 'POST', path: `/tasks/${T2}/complete` }),
    ]
    const c: OverlayCtx = { tree: overlayTree(tree, ops, me), me }
    const list = overlayTaskList(`list_id=${T}`, [], ops, c)
    expect(list.map((t) => [t.title, t.list_name, t.status_name, t.is_done])).toEqual([['Primera', 'Nueva', 'Hecho', true]])
  })
})

describe('colecciones y detalles', () => {
  const c: OverlayCtx = { tree, me: { id: 7, username: 'yo', name: 'Yo' } }
  it('docs: crear, renombrar y borrar; respeta el filtro de espacio', () => {
    const ops: PendingOp[] = [
      op({ method: 'POST', path: '/docs', body: { space_id: 1, title: 'Notas' }, temp: T }),
      op({ method: 'POST', path: '/docs', body: { space_id: 2, title: 'Otro' }, temp: T2 }),
      op({ method: 'PATCH', path: `/docs/${T}`, body: { title: 'Notas del viaje' } }),
      op({ method: 'DELETE', path: '/docs/3' }),
    ]
    const base = [{ id: 3, space_id: 1, title: 'Viejo', position: 1, updated_at: '', updated_by_name: null, updated_via: null }]
    const list = overlayCollection('/docs?space_id=1', base, ops, c)
    expect(list.map((d) => d.title)).toEqual(['Notas del viaje'])
    const detail = overlayDetail<{ id: number; title?: string; mentions?: unknown[] }>(`/docs/${T}`, null, ops, c)!
    expect(detail.title).toBe('Notas del viaje')
    expect(detail.mentions).toEqual([])
    expect(overlayDetail('/docs/3', { id: 3 }, ops, c)).toBeNull()
  })
  it('sprints y vistas en su colección', () => {
    const ops: PendingOp[] = [
      op({ method: 'POST', path: '/spaces/1/sprints', body: { name: 'S1', start_date: '2026-12-01', end_date: '2026-12-14' }, temp: T }),
      op({ method: 'POST', path: '/lists/1/views', body: { name: 'Mía', kind: 'board', config: {} }, temp: T2 }),
    ]
    expect(overlayCollection('/spaces/1/sprints', [], ops, c)[0]).toMatchObject({ id: T, name: 'S1', space_id: 1, goal: '' })
    expect(overlayCollection('/spaces/2/sprints', [], ops, c)).toEqual([])
    expect(overlayCollection('/lists/1/views', [], ops, c)[0]).toMatchObject({ id: T2, list_id: 1, kind: 'board' })
  })
  it('temporizador: iniciar y parar', () => {
    const start = op({ method: 'POST', path: '/tasks/5/timer', temp: T })
    expect(overlayTimer(null, [start], c)).toMatchObject({ task_id: 5, ended_at: null })
    expect(overlayTimer(null, [start, op({ method: 'POST', path: '/timer/stop' })], c)).toBeNull()
  })
})
