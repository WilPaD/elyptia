import { describe, expect, it } from 'vitest'
import {
  colorFor,
  describeUserAgent,
  dueState,
  initial,
  localToday,
  parseDurationMinutes,
  parseTags,
  positionBetween,
  POSITION_STEP,
  priorityInfo,
  statusForDone,
} from './format'
import type { Status } from './types'

const status = (id: number, is_done: boolean): Status => ({
  id,
  list_id: 1,
  name: `s${id}`,
  color: '#000',
  position: id,
  is_done,
})

describe('positionBetween', () => {
  it('pone el elemento en medio de sus vecinos', () => {
    expect(positionBetween(1024, 2048)).toBe(1536)
  })
  it('al final suma un paso, al principio lo resta', () => {
    expect(positionBetween(2048, undefined)).toBe(2048 + POSITION_STEP)
    expect(positionBetween(undefined, 1024)).toBe(1024 - POSITION_STEP)
  })
  it('en una columna vacía usa un paso', () => {
    expect(positionBetween()).toBe(POSITION_STEP)
  })
})

describe('dueState', () => {
  const today = '2026-12-11'
  it('marca vencidas y de hoy', () => {
    expect(dueState({ due_date: '2026-12-10', is_done: false }, today)).toBe('overdue')
    expect(dueState({ due_date: today, is_done: false }, today)).toBe('today')
    expect(dueState({ due_date: '2026-12-12', is_done: false }, today)).toBe('')
  })
  it('ignora tareas hechas o sin fecha', () => {
    expect(dueState({ due_date: '2020-01-01', is_done: true }, today)).toBe('')
    expect(dueState({ due_date: null, is_done: false }, today)).toBe('')
  })
})

describe('statusForDone', () => {
  const statuses = [status(1, false), status(2, false), status(3, true)]
  it('completar va al primer estado "hecho"', () => {
    expect(statusForDone(statuses, true)?.id).toBe(3)
  })
  it('reabrir va al primer estado abierto', () => {
    expect(statusForDone(statuses, false)?.id).toBe(1)
  })
  it('sin estado "hecho", usa el último', () => {
    expect(statusForDone([status(1, false), status(2, false)], true)?.id).toBe(2)
  })
})

describe('utilidades', () => {
  it('localToday da AAAA-MM-DD local', () => {
    expect(localToday(new Date(2026, 0, 5, 23, 30))).toBe('2026-01-05')
  })
  it('parseTags limpia y descarta vacías', () => {
    expect(parseTags(' rust, , api ,')).toEqual(['rust', 'api'])
  })
  it('colorFor es estable', () => {
    expect(colorFor('rust')).toBe(colorFor('rust'))
  })
  it('initial', () => {
    expect(initial('  personal')).toBe('P')
    expect(initial('')).toBe('?')
  })
  it('priorityInfo cae en "sin prioridad" con valores raros', () => {
    expect(priorityInfo(2).label).toBe('Alta')
    expect(priorityInfo(99).label).toBe('Sin prioridad')
  })
})

describe('describeUserAgent', () => {
  it('reconoce navegador y sistema', () => {
    expect(describeUserAgent('Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0')).toBe('Firefox en Linux')
    expect(
      describeUserAgent('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36'),
    ).toBe('Chrome en Windows')
    expect(describeUserAgent('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko)')).toBe('WebKit en Linux')
    expect(describeUserAgent('curl/8.9.0')).toBe('curl')
    expect(describeUserAgent('')).toBe('Dispositivo desconocido')
  })
})

describe('parseDurationMinutes', () => {
  it('acepta minutos sueltos y decimales', () => {
    expect(parseDurationMinutes('45')).toBe(45)
    expect(parseDurationMinutes('45 min')).toBe(45)
    expect(parseDurationMinutes('1,5')).toBe(2)
    expect(parseDurationMinutes('0')).toBeNull()
  })
  it('acepta horas:minutos', () => {
    expect(parseDurationMinutes('1:30')).toBe(90)
    expect(parseDurationMinutes('0:45')).toBe(45)
    expect(parseDurationMinutes('2:00')).toBe(120)
  })
  it('acepta formatos escritos con unidades', () => {
    expect(parseDurationMinutes('1h 24m')).toBe(84)
    expect(parseDurationMinutes('1h24m')).toBe(84)
    expect(parseDurationMinutes('1 h 24 min')).toBe(84)
    expect(parseDurationMinutes('1 hora y 24 minutos')).toBe(84)
    expect(parseDurationMinutes('1.5h')).toBe(90)
    expect(parseDurationMinutes('90m')).toBe(90)
    expect(parseDurationMinutes('2 horas')).toBe(120)
    expect(parseDurationMinutes('1H 24M')).toBe(84)
  })
  it('rechaza texto no reconocido', () => {
    expect(parseDurationMinutes('')).toBeNull()
    expect(parseDurationMinutes('mañana')).toBeNull()
    expect(parseDurationMinutes('1h algo')).toBeNull()
    expect(parseDurationMinutes('1h 24x')).toBeNull()
  })
})

describe('duraciones y repetición', async () => {
  const { fmtDuration, fmtClock, recurrenceLabel } = await import('./format')
  it('formatea', () => {
    expect(fmtDuration(45)).toBe('45 s')
    expect(fmtDuration(1500)).toBe('25 min')
    expect(fmtDuration(5400)).toBe('1 h 30 min')
    expect(fmtDuration(7200)).toBe('2 h')
    expect(fmtClock(3909)).toBe('1:05:09')
    expect(recurrenceLabel(null)).toBe('No se repite')
    expect(recurrenceLabel({ freq: 'weekly', interval: 1 })).toBe('Cada semana')
    expect(recurrenceLabel({ freq: 'monthly', interval: 3 })).toBe('Cada 3 meses')
    expect(recurrenceLabel({ freq: 'weekly', interval: 1, mode: 'copy' })).toBe('Cada semana (crea una copia)')
  })
})
