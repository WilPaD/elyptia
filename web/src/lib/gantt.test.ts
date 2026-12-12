import { describe, expect, it } from 'vitest'
import { barOf, dragDates, visibleRange } from './gantt'

const t = (start_date: string | null, due_date: string | null) => ({ start_date, due_date })

describe('barOf', () => {
  it('usa inicio y vencimiento, o un solo día', () => {
    expect(barOf(t('2026-12-01', '2026-12-05'))).toEqual({ start: '2026-12-01', end: '2026-12-05' })
    expect(barOf(t(null, '2026-12-05'))).toEqual({ start: '2026-12-05', end: '2026-12-05' })
    expect(barOf(t('2026-12-01', null))).toEqual({ start: '2026-12-01', end: '2026-12-01' })
    expect(barOf(t(null, null))).toBeNull()
  })
})

describe('visibleRange', () => {
  it('cubre las tareas con margen y al menos 6 semanas', () => {
    const r = visibleRange([t('2026-11-20', '2026-12-30')], '2026-12-11')
    expect(r).toEqual({ start: '2026-11-13', end: '2027-01-13' })
    const short = visibleRange([], '2026-12-11')
    expect(short.start).toBe('2026-12-04')
    expect(short.end).toBe('2027-01-14')
  })
})

describe('dragDates', () => {
  const task = t('2026-12-01', '2026-12-05')
  it('mover desplaza ambas fechas', () => {
    expect(dragDates(task, 'move', 3)).toEqual({ start_date: '2026-12-04', due_date: '2026-12-08' })
  })
  it('estirar el final o el inicio', () => {
    expect(dragDates(task, 'end', 2)).toEqual({ start_date: '2026-12-01', due_date: '2026-12-07' })
    expect(dragDates(task, 'start', -2)).toEqual({ start_date: '2026-11-29', due_date: '2026-12-05' })
  })
  it('un extremo no cruza el otro', () => {
    expect(dragDates(task, 'start', 10)).toEqual({ start_date: '2026-12-05', due_date: '2026-12-05' })
    expect(dragDates(task, 'end', -10)).toEqual({ start_date: '2026-12-01', due_date: '2026-12-01' })
  })
  it('solo con vencimiento: mover no inventa inicio; estirar el inicio lo crea', () => {
    expect(dragDates(t(null, '2026-12-05'), 'move', 1)).toEqual({ start_date: null, due_date: '2026-12-06' })
    expect(dragDates(t(null, '2026-12-05'), 'start', -3)).toEqual({ start_date: '2026-12-02', due_date: '2026-12-05' })
  })
})
