import { describe, expect, it } from 'vitest'
import { reminderPresets, toIsoWithZone } from './reminders'

describe('toIsoWithZone', () => {
  it('incluye la zona horaria local y representa el mismo instante', () => {
    const d = new Date(2026, 11, 11, 9, 5, 0)
    const s = toIsoWithZone(d)
    expect(s).toMatch(/^2026-12-11T09:05:00[+-]\d\d:\d\d$/)
    expect(new Date(s).getTime()).toBe(d.getTime())
  })
})

describe('reminderPresets', () => {
  it('por la mañana de un viernes: 1 h, esta tarde, mañana y lunes', () => {
    const p = reminderPresets(new Date(2026, 11, 11, 10, 0)) // viernes
    expect(p.map((x) => x.label)).toEqual(['En 1 hora', 'Esta tarde', 'Mañana 9:00', 'Lunes 9:00'])
    expect(p[3]!.at.getDay()).toBe(1)
    expect(p[3]!.at.getDate()).toBe(14)
  })
  it('un domingo por la noche: el lunes ya es mañana', () => {
    const p = reminderPresets(new Date(2026, 11, 13, 21, 0))
    expect(p.map((x) => x.label)).toEqual(['En 1 hora', 'Mañana 9:00'])
  })
})
