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

import SelectMenu from './SelectMenu.vue'
import TagsPicker from './TagsPicker.vue'
import AppCheckbox from './AppCheckbox.vue'
import AppRadio from './AppRadio.vue'
import AppSwitch from './AppSwitch.vue'

describe('SelectMenu', () => {
  const opts = [
    { value: 0, label: 'Sin prioridad' },
    { value: 1, label: 'Urgente' },
  ]
  it('abre el menú y emite el valor de la opción elegida', async () => {
    const w = mount(SelectMenu, {
      props: { modelValue: 0, options: opts, label: 'Prioridad' },
      global: { stubs: { teleport: true } },
    })
    await w.find('button[aria-label="Prioridad"]').trigger('click')
    expect(w.findAll('[role="option"]')).toHaveLength(2)
    await w.find('[role="option"][data-value="1"]').trigger('click')
    expect(w.emitted('update:modelValue')?.[0]).toEqual([1])
    w.unmount()
  })
  it('usa triggerLabel en el botón sin cambiar la opción del menú', async () => {
    const w = mount(SelectMenu, {
      props: {
        modelValue: 0,
        options: [{ value: 0, label: 'Sin prioridad', triggerLabel: 'Prioridad' }, opts[1]!],
        label: 'Prioridad',
      },
      global: { stubs: { teleport: true } },
    })
    expect(w.find('.select-label').text()).toBe('Prioridad')
    await w.find('button[aria-label="Prioridad"]').trigger('click')
    expect(w.find('[role="option"][data-value="0"]').text()).toContain('Sin prioridad')
    w.unmount()
  })
  it('filtra opciones si es buscable', async () => {
    const w = mount(SelectMenu, {
      props: { modelValue: 0, options: opts, label: 'Prioridad', searchable: true },
      global: { stubs: { teleport: true } },
    })
    await w.find('button[aria-label="Prioridad"]').trigger('click')
    await w.find('.select-search input').setValue('urg')
    expect(w.findAll('[role="option"]')).toHaveLength(1)
    expect(w.find('[role="option"]').text()).toContain('Urgente')
    w.unmount()
  })
})

describe('TagsPicker', () => {
  it('marca una etiqueta existente y crea una nueva con Enter', async () => {
    const w = mount(TagsPicker, {
      props: { modelValue: [], suggestions: ['docs'], label: 'Etiquetas' },
      global: { stubs: { teleport: true } },
    })
    await w.find('button[aria-label="Etiquetas"]').trigger('click')
    const input = w.find('.select-search input')
    await input.setValue('nueva')
    expect(w.find('[data-create]').text()).toContain('Crear «nueva»')
    await input.trigger('keydown', { key: 'Enter' })
    expect(w.emitted('update:modelValue')?.[0]).toEqual([['nueva']])
    await w.find('[data-tag="docs"]').trigger('click')
    expect(w.emitted('update:modelValue')?.[1]).toEqual([['nueva', 'docs']])
    w.unmount()
  })
  it('quita una etiqueta ya marcada', async () => {
    const w = mount(TagsPicker, {
      props: { modelValue: ['docs'], suggestions: ['docs'], label: 'Etiquetas' },
      global: { stubs: { teleport: true } },
    })
    await w.find('button[aria-label="Etiquetas"]').trigger('click')
    expect(w.find('[data-tag="docs"]').classes()).toContain('selected')
    await w.find('[data-tag="docs"]').trigger('click')
    expect(w.emitted('update:modelValue')?.[0]).toEqual([[]])
    w.unmount()
  })
})

import DateTimePicker from './DateTimePicker.vue'
import TimeInput from './TimeInput.vue'

describe('DateTimePicker', () => {
  it('abre el calendario propio y emite el día elegido', async () => {
    const w = mount(DateTimePicker, {
      props: { modelValue: '2026-12-18', label: 'Fecha' },
      global: { stubs: { teleport: true } },
    })
    await w.find('button[aria-label="Fecha"]').trigger('click')
    expect(w.find('.dt-grid').exists()).toBe(true)
    await w.find('[data-day="2026-12-21"]').trigger('click')
    expect(w.emitted('update:modelValue')?.[0]).toEqual(['2026-12-21'])
    w.unmount()
  })
})

describe('TimeInput', () => {
  it('normaliza y emite la hora escrita', async () => {
    const w = mount(TimeInput, { props: { modelValue: '09:00', label: 'Hora' } })
    await w.find('input').setValue('8:30')
    expect(w.emitted('update:modelValue')?.[0]).toEqual(['08:30'])
    w.unmount()
  })
})

describe('AppCheckbox', () => {
  it('alterna el valor y emite update:modelValue y change', async () => {
    const w = mount(AppCheckbox, { props: { modelValue: false, label: 'Aceptar' } })
    expect(w.attributes('role')).toBe('checkbox')
    expect(w.attributes('aria-checked')).toBe('false')
    await w.trigger('click')
    expect(w.emitted('update:modelValue')?.[0]).toEqual([true])
    expect(w.emitted('change')?.[0]).toEqual([true])
  })
  it('no emite cambios si está deshabilitada', async () => {
    const w = mount(AppCheckbox, { props: { modelValue: true, disabled: true } })
    await w.trigger('click')
    expect(w.emitted('update:modelValue')).toBeUndefined()
  })
})

describe('AppRadio', () => {
  it('solo emite cuando cambia de opción', async () => {
    const w = mount(AppRadio, { props: { modelValue: true, value: true, label: 'Todos' } })
    expect(w.attributes('role')).toBe('radio')
    expect(w.attributes('aria-checked')).toBe('true')
    await w.trigger('click')
    expect(w.emitted('update:modelValue')).toBeUndefined()
    await w.setProps({ modelValue: false })
    await w.trigger('click')
    expect(w.emitted('update:modelValue')?.[0]).toEqual([true])
  })
})

describe('AppSwitch', () => {
  it('emite el nuevo estado con role switch', async () => {
    const w = mount(AppSwitch, { props: { modelValue: false, label: 'Activar' } })
    expect(w.attributes('role')).toBe('switch')
    expect(w.attributes('aria-checked')).toBe('false')
    await w.trigger('click')
    expect(w.emitted('update:modelValue')?.[0]).toEqual([true])
    expect(w.emitted('change')?.[0]).toEqual([true])
  })
})
