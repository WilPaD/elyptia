// Creación rápida con una línea:
//   "Revisar PR vence:viernes !alta #backend @yo lista:Sprint repite:semanal"
// Lo que no se reconoce queda en el título.

import { addDays } from './viewEngine'
import type { Freq, Member, Priority, Recurrence } from './types'

export interface ParsedTask {
  title: string
  due_date?: string
  start_date?: string
  priority?: Priority
  tags: string[]
  assignees: number[]
  /** Nombre de lista indicado con `lista:` (se resuelve fuera). */
  list?: string
  recurrence?: Recurrence
  /** Partes reconocidas, para mostrarlas al usuario. */
  chips: string[]
}

export interface ParseCtx {
  /** AAAA-MM-DD */
  today: string
  meId: number | null
  members: Pick<Member, 'id' | 'username' | 'name'>[]
}

const WEEKDAYS: Record<string, number> = {
  domingo: 0, sunday: 0, dom: 0,
  lunes: 1, monday: 1, lun: 1,
  martes: 2, tuesday: 2, mar: 2,
  miercoles: 3, 'miércoles': 3, wednesday: 3, mie: 3, 'mié': 3,
  jueves: 4, thursday: 4, jue: 4,
  viernes: 5, friday: 5, vie: 5,
  sabado: 6, 'sábado': 6, saturday: 6, sab: 6, 'sáb': 6,
}

const PRIORITY_WORDS: Record<string, Priority> = {
  urgente: 1, urgent: 1, '1': 1,
  alta: 2, high: 2, '2': 2,
  normal: 3, media: 3, medium: 3, '3': 3,
  baja: 4, low: 4, '4': 4,
}

const FREQ_WORDS: Record<string, Freq> = {
  diaria: 'daily', diario: 'daily', dia: 'daily', 'día': 'daily', daily: 'daily',
  semanal: 'weekly', semana: 'weekly', weekly: 'weekly',
  mensual: 'monthly', mes: 'monthly', monthly: 'monthly',
  anual: 'yearly', 'año': 'yearly', ano: 'yearly', yearly: 'yearly',
}

function dow(day: string): number {
  const [y = 0, m = 1, d = 1] = day.split('-').map(Number)
  return new Date(Date.UTC(y, m - 1, d)).getUTCDay()
}

/** "hoy", "mañana", "viernes", "+3d", "+2s", "2026-12-20", "20/12", "20/12/2027". */
export function parseDate(word: string, today: string): string | null {
  const w = word.toLowerCase().normalize('NFC')
  if (['hoy', 'today'].includes(w)) return today
  if (['mañana', 'manana', 'tomorrow'].includes(w)) return addDays(today, 1)
  if (['pasado', 'pasadomañana', 'pasado-mañana'].includes(w)) return addDays(today, 2)
  if (w in WEEKDAYS) {
    // Próximo día con ese nombre (si es hoy, el de la semana que viene).
    const ahead = (WEEKDAYS[w]! - dow(today) + 7) % 7 || 7
    return addDays(today, ahead)
  }
  let m = /^\+(\d{1,3})([dsw])$/.exec(w)
  if (m) return addDays(today, Number(m[1]) * (m[2] === 'd' ? 1 : 7))
  if (/^\d{4}-\d{2}-\d{2}$/.test(w)) return w
  m = /^(\d{1,2})\/(\d{1,2})(?:\/(\d{4}))?$/.exec(w)
  if (m) {
    const [, d, mo, y] = m
    let year = y ? Number(y) : Number(today.slice(0, 4))
    const iso = (yr: number) => `${yr}-${mo!.padStart(2, '0')}-${d!.padStart(2, '0')}`
    // Sin año y ya pasada: el año que viene.
    if (!y && iso(year) < today) year++
    const candidate = iso(year)
    const check = new Date(`${candidate}T00:00:00Z`)
    return Number.isNaN(check.getTime()) || check.toISOString().slice(0, 10) !== candidate ? null : candidate
  }
  return null
}

export function parseQuickTask(text: string, ctx: ParseCtx): ParsedTask {
  const out: ParsedTask = { title: '', tags: [], assignees: [], chips: [] }
  const rest: string[] = []
  // Admite valores entre comillas: lista:"Mi lista"
  const tokens = text.match(/\S+:"[^"]*"|\S+/g) ?? []

  for (const raw of tokens) {
    const token = raw.replace(/:"([^"]*)"$/, ':$1')
    const lower = token.toLowerCase()
    const [key, ...vals] = token.split(':')
    const value = vals.join(':')
    const k = (key ?? '').toLowerCase()

    if (value && ['vence', 'due', 'para', 'fecha'].includes(k)) {
      const d = parseDate(value, ctx.today)
      if (d) {
        out.due_date = d
        out.chips.push(`Vence ${d}`)
        continue
      }
    }
    if (value && ['inicio', 'start', 'empieza', 'desde'].includes(k)) {
      const d = parseDate(value, ctx.today)
      if (d) {
        out.start_date = d
        out.chips.push(`Inicio ${d}`)
        continue
      }
    }
    if (value && ['prioridad', 'priority', 'p'].includes(k) && value.toLowerCase() in PRIORITY_WORDS) {
      out.priority = PRIORITY_WORDS[value.toLowerCase()]
      out.chips.push(`Prioridad ${value}`)
      continue
    }
    if (lower.startsWith('!') && lower.slice(1) in PRIORITY_WORDS) {
      out.priority = PRIORITY_WORDS[lower.slice(1)]
      out.chips.push(`Prioridad ${token.slice(1)}`)
      continue
    }
    if (value && ['lista', 'list', 'en'].includes(k)) {
      out.list = value
      out.chips.push(`Lista ${value}`)
      continue
    }
    if (value && ['repite', 'cada', 'repeat', 'every'].includes(k) && value.toLowerCase() in FREQ_WORDS) {
      out.recurrence = { freq: FREQ_WORDS[value.toLowerCase()]!, interval: 1 }
      out.chips.push(`Se repite (${value})`)
      continue
    }
    if (token.length > 1 && token.startsWith('#')) {
      const tag = token.slice(1)
      if (!out.tags.some((t) => t.toLowerCase() === tag.toLowerCase())) out.tags.push(tag)
      out.chips.push(`#${tag}`)
      continue
    }
    if (token.length > 1 && token.startsWith('@')) {
      const who = lower.slice(1)
      const id =
        ['yo', 'me'].includes(who) && ctx.meId !== null
          ? ctx.meId
          : ctx.members.find((m) => m.username.toLowerCase() === who || m.name.toLowerCase() === who)?.id
      if (id !== undefined) {
        if (!out.assignees.includes(id)) out.assignees.push(id)
        out.chips.push(`@${token.slice(1)}`)
        continue
      }
    }
    rest.push(raw)
  }
  out.title = rest.join(' ').trim()
  return out
}
