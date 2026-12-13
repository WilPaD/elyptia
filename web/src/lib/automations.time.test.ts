import { describe, expect, it } from 'vitest'
import { blankTrigger, describeAutomation, describeTrigger, validateRule } from './automations'

describe('automatizaciones por fecha y hora', () => {
  it('describe los disparadores', () => {
    expect(describeTrigger({ event: 'due_date_arrives', days_before: 0, at: '09:00' })).toBe('Llega la fecha límite (a las 09:00)')
    expect(describeTrigger({ event: 'due_date_arrives', days_before: 2, at: '08:30' })).toBe('Faltan 2 días para la fecha límite (a las 08:30)')
    expect(describeTrigger({ event: 'due_date_arrives', days_before: -1 })).toBe('Pasó 1 día de la fecha límite (a las 09:00)')
    expect(describeTrigger({ event: 'schedule', every: 'week', weekdays: [5, 1], at: '08:00' })).toBe('Cada lunes y viernes a las 08:00')
    expect(describeTrigger({ event: 'schedule', every: 'month', day_of_month: 15, at: '10:00' })).toBe('El día 15 de cada mes a las 10:00')
  })
  it('describe una programada', () => {
    const text = describeAutomation({
      trigger: { event: 'schedule', every: 'day', at: '07:00' },
      conditions: [{ field: 'due', op: 'not_empty' }],
      actions: [{ type: 'create_task', title: 'Planificar el día', due_in_days: 0 }, { type: 'add_tag', tag: 'hoy' }],
    })
    expect(text).toBe('Cada día a las 07:00: crear la tarea «Planificar el día» que vence ese día; a las tareas abiertas en las que vencimiento tiene fecha: añadir la etiqueta «hoy».')
  })
  it('valida lo mínimo', () => {
    const base = { name: 'x', conditions: [], actions: [{ type: 'add_tag', tag: 'a' }] }
    expect(validateRule({ ...base, trigger: blankTrigger('schedule') })).toMatch(/condición/)
    expect(validateRule({ ...base, trigger: { ...blankTrigger('schedule'), weekdays: [] } })).toMatch(/día de la semana/)
    expect(validateRule({ ...base, actions: [{ type: 'create_task', title: 'Hola' }], trigger: blankTrigger('schedule') })).toBeNull()
    expect(validateRule({ ...base, trigger: blankTrigger('due_date_arrives') })).toBeNull()
  })
})
