import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import QuickAdd from './QuickAdd.vue'
import StatusDot from './StatusDot.vue'
import TaskMeta from './TaskMeta.vue'
import type { Task } from '@/lib/types'

const task = (over: Partial<Task> = {}): Task => ({
  id: 1,
  list_id: 1,
  list_name: 'Tareas',
  space_id: 1,
  parent_id: null,
  status_id: 1,
  status_name: 'Por hacer',
  status_color: '#94a3b8',
  is_done: false,
  title: 'Prueba',
  description: '',
  priority: 0,
  start_date: null,
  due_date: null,
  recurrence: null,
  tags: [],
  assignees: [],
  fields: {},
  position: 1024,
  subtask_count: 0,
  blocked: false,
  time_spent: 0,
  created_at: '2026-12-01T00:00:00Z',
  updated_at: '2026-12-01T00:00:00Z',
  created_by_name: 'Yo',
  updated_by_name: 'Yo',
  created_via: null,
  updated_via: null,
  ...over,
})

describe('StatusDot', () => {
  it('emite toggle sin propagar el clic', async () => {
    const w = mount(StatusDot, { props: { color: '#fff', done: true } })
    expect(w.classes()).toContain('on')
    await w.trigger('click')
    expect(w.emitted('toggle')).toHaveLength(1)
  })
})

describe('TaskMeta', () => {
  it('marca en rojo una fecha vencida', () => {
    const w = mount(TaskMeta, { props: { task: task({ due_date: '2000-01-01' }), show: 'due' } })
    expect(w.find('.due').classes()).toContain('overdue')
  })
  it('muestra la prioridad con su nombre', () => {
    const w = mount(TaskMeta, { props: { task: task({ priority: 1 }), show: 'priority' } })
    expect(w.text()).toContain('Urgente')
  })
  it('no pinta nada si no hay dato', () => {
    const w = mount(TaskMeta, { props: { task: task(), show: 'tags' } })
    expect(w.text()).toBe('')
  })
})

describe('QuickAdd', () => {
  it('Enter envía el título y deja el campo listo para otro', async () => {
    const w = mount(QuickAdd)
    await w.find('button').trigger('click')
    const input = w.find('input')
    await input.setValue('  Nueva tarea  ')
    await input.trigger('keydown', { key: 'Enter' })
    expect(w.emitted('submit')?.[0]).toEqual(['Nueva tarea'])
    expect((input.element as HTMLInputElement).value).toBe('')
  })
  it('Esc cancela', async () => {
    const w = mount(QuickAdd)
    await w.find('button').trigger('click')
    await w.find('input').trigger('keydown', { key: 'Escape' })
    expect(w.find('input').exists()).toBe(false)
  })
})
