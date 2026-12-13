import { describe, expect, it } from 'vitest'
import { hasOwnFilters, sizeClass, widgetQuery } from './dashboard'

describe('widgets configurables', () => {
  it('solo piden sus estadísticas si tienen filtros propios', () => {
    expect(hasOwnFilters({ type: 'by_status' })).toBe(false)
    expect(hasOwnFilters({ type: 'by_status', size: 'md', title: 'x' })).toBe(false)
    expect(hasOwnFilters({ type: 'by_status', assignee: 'me' })).toBe(true)
    expect(hasOwnFilters({ type: 'by_status', priority: 0 })).toBe(true)
  })
  it('consulta con la lista del panel si no tienen la suya', () => {
    expect(widgetQuery({ type: 'by_status', tag: ' web ' }, 3)).toEqual({ list_id: 3, tag: 'web' })
    expect(widgetQuery({ type: 'completed_per_week', list_id: 5, weeks: 12 }, 3)).toEqual({ list_id: 5, weeks: 12 })
    expect(widgetQuery({ type: 'by_status' }, null)).toEqual({})
  })
  it('tamaño: el elegido o el del tipo', () => {
    expect(sizeClass({ type: 'totals' })).toBe('size-lg')
    expect(sizeClass({ type: 'by_status' })).toBe('size-sm')
    expect(sizeClass({ type: 'by_status', size: 'md' })).toBe('size-md')
  })
})
