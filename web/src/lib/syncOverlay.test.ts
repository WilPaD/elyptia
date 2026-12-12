import { describe, expect, it } from 'vitest'
import { makeTask } from '@/test/factories'
import { overlayTaskDetail, overlayTaskList, remapOp, type OverlayCtx, type PendingOp } from './syncOverlay'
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

  it('aplica cambios a la tarea y a sus subtareas', () => {
    const base = { ...makeTask({ id: 1, title: 'Uno' }), subtasks: [makeTask({ id: 3, title: 'Sub' })], comments: [], statuses: [], blocked_by: [], blocking: [], time_entries: [], activity: [], mentioned_in: [], reminders: [] } as TaskDetail
    const d = overlayTaskDetail(1, base, [op({ body: { due_date: '2026-12-20' } }), op({ path: '/tasks/3', body: { title: 'Sub bis' } })], ctx)!
    expect(d.due_date).toBe('2026-12-20')
    expect(d.subtasks[0]!.title).toBe('Sub bis')
  })
})

it('remapOp cambia ids provisionales por los reales', () => {
  const o = remapOp(op({ method: 'POST', path: '/tasks/-5/comments', body: { body: 'x' } }), { [-5]: 42 })
  expect(o.path).toBe('/tasks/42/comments')
  expect(remapOp(op({ method: 'POST', path: '/tasks', body: { parent_id: -5 } }), { [-5]: 42 }).body!.parent_id).toBe(42)
})
