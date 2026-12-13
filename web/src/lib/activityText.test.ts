import { describe, expect, it } from 'vitest'
import { describeActivity, describeChange } from './activityText'

describe('describeActivity', () => {
  it('describe cambios de campos', () => {
    const text = describeActivity({
      kind: 'task_updated',
      data: {
        changes: [
          { field: 'status', from: 'Por hacer', to: 'En progreso' },
          { field: 'priority', from: 3, to: 1 },
          { field: 'due_date', from: null, to: '2026-12-24' },
          { field: 'assignees', from: ['Ana'], to: [] },
          { field: 'custom', name: 'Cliente' },
          { field: 'description' },
        ],
      },
    })
    expect(text).toContain('movió de «Por hacer» a «En progreso»')
    expect(text).toContain('cambió la prioridad de Normal a Urgente')
    expect(text).toMatch(/puso la fecha límite: 24 dic/)
    expect(text).toContain('quitó los responsables')
    expect(text).toContain('cambió «Cliente»')
    expect(text).toContain('editó la descripción')
  })

  it('otros tipos', () => {
    expect(describeActivity({ kind: 'task_completed', data: {} })).toBe('completó la tarea')
    expect(describeActivity({ kind: 'comment_added', data: { body: 'Listo' } })).toBe('comentó: «Listo»')
    expect(describeActivity({ kind: 'task_recurred', data: { next_due: '2026-12-18' } })).toMatch(/se repetirá el 18 dic/)
    expect(describeActivity({ kind: 'task_recurred_copy', data: { next_due: '2026-12-18', copy_id: 9 } })).toMatch(/creó la siguiente, que vence el 18 dic/)
    expect(describeActivity({ kind: 'dependency_added', data: { title: 'Diseño' } })).toBe('la hizo esperar a «Diseño»')
  })
})

describe('fase 3', () => {
  it('recordatorios, puntos y sprint', () => {
    expect(describeActivity({ kind: 'reminder', data: { note: 'Llamar' } })).toBe('te recuerda: «Llamar»')
    expect(describeActivity({ kind: 'reminder', data: { note: '' } })).toBe('te recuerda esta tarea')
    expect(describeChange({ field: 'points', from: null, to: 3 })).toBe('puso los puntos: «3»')
    expect(describeChange({ field: 'sprint', from: 'S1', to: 'S2' })).toBe('cambió el sprint de «S1» a «S2»')
  })
})
