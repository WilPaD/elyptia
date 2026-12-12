import { describe, expect, it } from 'vitest'
import { parseDate, parseQuickTask } from './quickParse'

// 2026-12-11 es viernes
const today = '2026-12-11'
const ctx = {
  today,
  meId: 1,
  members: [
    { id: 1, username: 'wilbert', name: 'Wilbert' },
    { id: 2, username: 'ana', name: 'Ana' },
  ],
}

describe('parseDate', () => {
  it('palabras relativas', () => {
    expect(parseDate('hoy', today)).toBe('2026-12-11')
    expect(parseDate('mañana', today)).toBe('2026-12-12')
    expect(parseDate('pasado', today)).toBe('2026-12-13')
    expect(parseDate('+3d', today)).toBe('2026-12-14')
    expect(parseDate('+2s', today)).toBe('2026-12-25')
  })

  it('días de la semana: el próximo (si es hoy, la semana que viene)', () => {
    expect(parseDate('lunes', today)).toBe('2026-12-14')
    expect(parseDate('viernes', today)).toBe('2026-12-18')
    expect(parseDate('Sábado', today)).toBe('2026-12-12')
  })

  it('fechas explícitas', () => {
    expect(parseDate('2027-01-05', today)).toBe('2027-01-05')
    expect(parseDate('20/12', today)).toBe('2026-12-20')
    expect(parseDate('5/1', today)).toBe('2027-01-05')
    expect(parseDate('31/2', today)).toBeNull()
    expect(parseDate('algo', today)).toBeNull()
  })
})

describe('parseQuickTask', () => {
  it('extrae todo y deja el resto como título', () => {
    const p = parseQuickTask('Revisar PR vence:viernes !alta #backend #Backend @yo @ana lista:Sprint repite:semanal', ctx)
    expect(p.title).toBe('Revisar PR')
    expect(p.due_date).toBe('2026-12-18')
    expect(p.priority).toBe(2)
    expect(p.tags).toEqual(['backend'])
    expect(p.assignees).toEqual([1, 2])
    expect(p.list).toBe('Sprint')
    expect(p.recurrence).toEqual({ freq: 'weekly', interval: 1 })
    expect(p.chips.length).toBeGreaterThan(5)
  })

  it('admite listas con espacios entre comillas, inicio y prioridad con clave', () => {
    const p = parseQuickTask('Plan lista:"Mi lista" inicio:hoy prioridad:urgente', ctx)
    expect(p).toMatchObject({ title: 'Plan', list: 'Mi lista', start_date: today, priority: 1 })
  })

  it('lo que no reconoce queda en el título', () => {
    const p = parseQuickTask('Enviar a ana@acme.com vence:nunca !rara @desconocido', ctx)
    expect(p.title).toBe('Enviar a ana@acme.com vence:nunca !rara @desconocido')
    expect(p.chips).toEqual([])
  })
})
