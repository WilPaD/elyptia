// Ayudas para programar recordatorios.

/** ISO 8601 con la zona horaria local (p. ej. 2026-12-11T09:00:00+01:00). */
export function toIsoWithZone(d: Date): string {
  const pad = (n: number) => String(Math.abs(n)).padStart(2, '0')
  const off = -d.getTimezoneOffset()
  const sign = off >= 0 ? '+' : '-'
  return (
    `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}` +
    `${sign}${pad(Math.trunc(off / 60))}:${pad(off % 60)}`
  )
}

/** Atajos: en 1 hora, esta tarde (18:00, si aún no ha pasado), mañana a las 9 y el lunes a las 9. */
export function reminderPresets(now: Date): { label: string; at: Date }[] {
  const at = (days: number, h: number) => {
    const d = new Date(now)
    d.setDate(d.getDate() + days)
    d.setHours(h, 0, 0, 0)
    return d
  }
  const out = [{ label: 'En 1 hora', at: new Date(now.getTime() + 3600_000) }]
  if (now.getHours() < 17) out.push({ label: 'Esta tarde', at: at(0, 18) })
  out.push({ label: 'Mañana 9:00', at: at(1, 9) })
  const toMonday = ((8 - now.getDay()) % 7) || 7
  if (toMonday > 1) out.push({ label: 'Lunes 9:00', at: at(toMonday, 9) })
  return out
}
