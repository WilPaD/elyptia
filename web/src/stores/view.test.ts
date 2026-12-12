import { beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useView } from './view'
import { useWorkspace } from './workspace'

describe('store de vistas', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    localStorage.clear()
  })

  it('detecta cambios sin guardar en una vista guardada y los descarta', () => {
    const ws = useWorkspace()
    ws.listId = 1
    ws.views = [
      { id: 5, list_id: 1, name: 'Urgentes', kind: 'table', config: { filters: [{ field: 'priority', op: 'is', value: [1] }] }, position: 1 },
    ]
    const view = useView()
    view.open(1, 'list', 5)
    expect(view.kind).toBe('table')
    expect(view.saved?.name).toBe('Urgentes')
    expect(view.dirty).toBe(false)

    view.config.filters.push({ field: 'due', op: 'overdue' })
    expect(view.dirty).toBe(true)

    view.reset()
    expect(view.dirty).toBe(false)
    expect(view.config.filters).toHaveLength(1)
  })

  it('recuerda la configuración sin guardar por lista y tipo', async () => {
    const ws = useWorkspace()
    ws.listId = 1
    const view = useView()
    view.open(1, 'board', null)
    view.config.showClosed = false
    await Promise.resolve()
    // Otra pestaña del navegador abriría la misma configuración
    setActivePinia(createPinia())
    const ws2 = useWorkspace()
    ws2.listId = 1
    const again = useView()
    again.open(1, 'board', null)
    expect(again.config.showClosed).toBe(false)
    again.open(1, 'list', null)
    expect(again.config.showClosed).toBe(true)
  })
})
