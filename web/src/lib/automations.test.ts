import { describe, expect, it } from 'vitest'
import { describeAutomation, opsFor, validateRule } from './automations'

describe('describeAutomation', () => {
  it('describe disparador, condiciones y acciones', () => {
    const text = describeAutomation({
      trigger: { event: 'status_changed', to: 'Hecho' },
      conditions: [
        { field: 'priority', op: 'is', value: 1 },
        { field: 'assignee', op: 'empty' },
      ],
      actions: [
        { type: 'add_comment', body: 'Listo' },
        { type: 'set_due_in_days', days: 1 },
      ],
    })
    expect(text).toBe('Cuando cambia el estado a «Hecho», si prioridad es urgente y responsable está vacío: comentar «Listo», vencer dentro de 1 día.')
  })

  it('sin condiciones', () => {
    expect(describeAutomation({ trigger: { event: 'task_created' }, conditions: [], actions: [{ type: 'add_assignee', user: 'me' }] })).toBe(
      'Cuando se crea una tarea: asignar a quien lo provoca.',
    )
  })
})

describe('validateRule', () => {
  const base = { name: 'x', trigger: { event: 'task_created' }, conditions: [], actions: [{ type: 'add_tag', tag: 'a' }] }
  it('acepta una regla completa', () => expect(validateRule(base)).toBeNull())
  it('pide nombre y acciones', () => {
    expect(validateRule({ ...base, name: ' ' })).toMatch(/nombre/)
    expect(validateRule({ ...base, actions: [] })).toMatch(/acción/)
  })
  it('detecta valores vacíos', () => {
    expect(validateRule({ ...base, actions: [{ type: 'add_tag', tag: '' }] })).toMatch(/Completa/)
    expect(validateRule({ ...base, conditions: [{ field: 'tag', op: 'is', value: '' }] })).toMatch(/condiciones/)
    expect(validateRule({ ...base, conditions: [{ field: 'due', op: 'empty' }] })).toBeNull()
  })
})

it('opsFor según el campo', () => {
  expect(opsFor('due').map((o) => o.value)).toEqual(['empty', 'not_empty'])
  expect(opsFor('cf:Cliente').length).toBe(4)
  expect(opsFor('priority').map((o) => o.value)).toEqual(['is', 'is_not'])
})
