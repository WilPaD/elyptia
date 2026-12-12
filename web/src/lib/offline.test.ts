import { beforeEach, describe, expect, it } from 'vitest'
import { _resetForTests, cachePut, enqueue, flush, syncState, withPending, type SendResult } from './offline'
import type { PendingOp } from './syncOverlay'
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

  it('las lecturas incluyen lo pendiente', async () => {
    await enqueue('PATCH', '/tasks/1', { title: 'Cambiada' }, 'cambiar una tarea')
    const list = await withPending('/tasks?list_id=1', [makeTask({ id: 1, title: 'Original' })])
    expect(list![0]!.title).toBe('Cambiada')
  })
})
