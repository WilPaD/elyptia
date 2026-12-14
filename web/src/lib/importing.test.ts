import { describe, expect, it } from 'vitest'
import { clickupMinutes, describeCounts, looksLikeElyptiaExport } from './importing'

describe('describeCounts', () => {
  it('une con comas e «y», en singular o plural', () => {
    expect(describeCounts({ tasks: 12, docs: 1, comments: 0, lists: 3 })).toBe('12 tareas, 1 doc y 3 listas')
    expect(describeCounts({ tasks: 1 })).toBe('1 tarea')
    expect(describeCounts({})).toBe('nada')
  })
})

describe('clickupMinutes', () => {
  it('estima por listas, páginas y comentarios', () => {
    const spaces = [{ id: 's', name: 'S', lists: 4, tasks: 250 }]
    expect(clickupMinutes(spaces, false, false)).toBe(1)
    expect(clickupMinutes(spaces, true, true)).toBe(3)
  })
})

it('reconoce un export de Elyptia', () => {
  expect(looksLikeElyptiaExport('{\n  "format": "elyptia-export", "version": 1 }')).toBe(true)
  // Las copias de cuando el proyecto se llamaba «Orbita»
  expect(looksLikeElyptiaExport('{"format": "orbita-export", "version": 1 }')).toBe(true)
  expect(looksLikeElyptiaExport('Título,Estado\nUna,Hecho')).toBe(false)
})
