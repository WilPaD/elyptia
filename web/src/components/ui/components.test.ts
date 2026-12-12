import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import QuickAdd from './QuickAdd.vue'
import StatusDot from './StatusDot.vue'
import TaskMeta from './TaskMeta.vue'
import type { Task } from '@/lib/types'
import { makeTask } from '@/test/factories'

const task = (over: Partial<Task> = {}): Task => makeTask({ title: 'Prueba', ...over })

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
