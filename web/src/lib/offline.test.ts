import { beforeEach, describe, expect, it } from 'vitest'
import { _resetForTests, cacheGet, cachePut, enqueue, flush, queueable, syncState, withPending, type SendResult } from './offline'
import type { PendingOp } from './syncOverlay'
import { setActiveWorkspaceId } from './workspaceContext'
import { makeTask } from '@/test/factories'

describe('cola sin conexión', () => {
  beforeEach(async () => {
    await _resetForTests()
  })

  it('envía en orden, traduce ids provisionales y avisa de lo descartado o rechazado', async () => {
    await cachePut('/tree', [])
    const created = (await enqueue('POST', '/tasks', { list_id: 1, title: 'Nueva' }, 'crear «Nueva»')) as { id: number }
    expect(created.id).toBeLessThan(0)
    await enqueue('POST', `/tasks/${created.id}/comments`, { body: 'Hola' }, 'comentar')
    await enqueue('PATCH', '/tasks/1', { title: 'Viejo' }, 'cambiar una tarea')
    await enqueue('PATCH', '/tasks/2', { title: 'x' }, 'cambiar una tarea')
    expect(syncState.pending).toBe(4)

    const sent: PendingOp[] = []
    const send = async (op: PendingOp): Promise<SendResult> => {
      sent.push(op)
      if (op.path === '/tasks') return { ok: true, status: 200, json: { id: 99 }, ignored: null }
      if (op.path === '/tasks/1') return { ok: true, status: 200, json: {}, ignored: 'title' }
      if (op.path === '/tasks/2') return { ok: false, status: 404, json: { error: 'no encontrado: tarea 2' }, ignored: null }
      return { ok: true, status: 200, json: {}, ignored: null }
    }
    expect(await flush(send)).toBe(true)
    expect(sent.map((o) => o.path)).toEqual(['/tasks', '/tasks/99/comments', '/tasks/1', '/tasks/2'])
    expect(sent[0]!.key).toBeTruthy()
    expect(sent.every((o) => o.at > 0)).toBe(true)
    expect(syncState.pending).toBe(0)
    expect(syncState.notices).toEqual([
      'Al cambiar una tarea: no se cambió el título porque alguien lo cambió después.',
      'No se pudo cambiar una tarea: no encontrado: tarea 2.',
    ])
  })

  it('sin conexión se para y conserva la cola', async () => {
    await enqueue('PATCH', '/tasks/1', { title: 'A' }, 'cambiar una tarea')
    await enqueue('PATCH', '/tasks/1', { title: 'B' }, 'cambiar una tarea')
    const fails = async (): Promise<SendResult> => {
      throw new Error('red')
    }
    await flush(fails)
    expect(syncState.pending).toBe(2)
    expect(syncState.online).toBe(false)
  })

  it('crear y borrar sin conexión se anulan', async () => {
    const t = (await enqueue('POST', '/tasks', { list_id: 1, title: 'Efímera' }, 'crear')) as { id: number }
    await enqueue('PATCH', `/tasks/${t.id}`, { title: 'Otra' }, 'cambiar una tarea')
    await enqueue('DELETE', `/tasks/${t.id}`, undefined, 'eliminar una tarea')
    expect(syncState.pending).toBe(0)
  })

  it('todo se puede encolar salvo la cuenta, importar, exportar y push', () => {
    expect(queueable('POST', '/spaces', { name: 'Viaje' })).toBe('crear un espacio «Viaje»')
    expect(queueable('POST', '/lists/3/statuses', { name: 'Pagado' })).toBe('crear un estado «Pagado»')
    expect(queueable('PATCH', '/docs/4', { title: 'X' })).toBe('cambiar un doc «X»')
    expect(queueable('DELETE', '/sprints/2', undefined)).toBe('eliminar un sprint')
    expect(queueable('POST', '/tasks/3/timer', undefined)).toBe('iniciar el temporizador')
    for (const p of ['/auth/password', '/tokens', '/import', '/push/subscriptions']) expect(queueable('POST', p, {})).toBeNull()
  })

  it('una lista nueva sin conexión: sus estados se enlazan con los del servidor', async () => {
    await cachePut('/tree', [{ id: 1, name: 'Trabajo', color: '#000', position: 1, created_at: '', agent_instructions: '', role: 'owner', folders: [], lists: [], fields: [], members: [] }])
    const list = (await enqueue('POST', '/lists', { space_id: 1, name: 'Nueva' }, 'crear una lista')) as { id: number; statuses: { id: number }[] }
    expect(list.statuses).toHaveLength(3)
    const enCurso = list.statuses[1]!.id
    await enqueue('POST', '/tasks', { list_id: list.id, title: 'T', status_id: enCurso }, 'crear')
    const sent: PendingOp[] = []
    await flush(async (o) => {
      sent.push(o)
      if (o.path === '/lists') return { ok: true, status: 200, json: { id: 50, statuses: [{ id: 501 }, { id: 502 }, { id: 503 }] }, ignored: null }
      return { ok: true, status: 200, json: { id: 60 }, ignored: null }
    })
    expect(sent[1]!.body).toMatchObject({ list_id: 50, status_id: 502 })
  })

  it('borrar algo creado sin conexión anula también lo que dependía de ello', async () => {
    const space = (await enqueue('POST', '/spaces', { name: 'Efímero' }, 'crear')) as { id: number }
    const list = (await enqueue('POST', '/lists', { space_id: space.id, name: 'L' }, 'crear')) as { id: number }
    await enqueue('POST', '/tasks', { list_id: list.id, title: 'T' }, 'crear')
    await enqueue('PATCH', '/tasks/1', { title: 'Ajena' }, 'cambiar una tarea')
    await enqueue('DELETE', `/spaces/${space.id}`, undefined, 'eliminar')
    expect(syncState.pending).toBe(1)
  })

  it('las lecturas incluyen lo pendiente', async () => {
    await enqueue('PATCH', '/tasks/1', { title: 'Cambiada' }, 'cambiar una tarea')
    const list = await withPending('/tasks?list_id=1', [makeTask({ id: 1, title: 'Original' })])
    expect(list![0]!.title).toBe('Cambiada')
  })

  it('separa caché y pendientes por workspace', async () => {
    const space = (name: string) => ({
      id: name === 'W1' ? 1 : 2,
      name,
      color: '#000',
      position: 1,
      created_at: '',
      agent_instructions: '',
      role: 'owner' as const,
      folders: [],
      lists: [],
      fields: [],
      members: [],
    })
    setActiveWorkspaceId(1)
    await cachePut('/tree', [space('W1')])
    await enqueue('PATCH', '/tasks/1', { title: 'Cambio de W1' }, 'cambiar una tarea')
    setActiveWorkspaceId(2)
    await cachePut('/tree', [space('W2')])
    expect(await cacheGet('/tree')).toEqual([space('W2')])
    // Un cambio pendiente de W1 no se ve en W2
    const listW2 = await withPending('/tasks?list_id=1', [makeTask({ id: 1, title: 'Original' })])
    expect(listW2![0]!.title).toBe('Original')
    setActiveWorkspaceId(1)
    expect(await cacheGet('/tree')).toEqual([space('W1')])
    const listW1 = await withPending('/tasks?list_id=1', [makeTask({ id: 1, title: 'Original' })])
    expect(listW1![0]!.title).toBe('Cambio de W1')
    // Los cambios de workspaces no se encolan sin conexión (son de cuenta)
    expect(queueable('POST', '/workspaces', { name: 'Nuevo' })).toBeNull()
  })
})
