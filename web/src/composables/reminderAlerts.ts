// Avisos de recordatorio en el navegador (la app de escritorio usa notificaciones del sistema).
import { ref, watch } from 'vue'
import { api } from '@/lib/api'
import { pushActive } from './push'

const KEY = 'elyptia.browserNotify'

export const browserNotify = ref(localStorage.getItem(KEY) === '1')
watch(browserNotify, (on) => localStorage.setItem(KEY, on ? '1' : '0'))

/** Última notificación vista: lo anterior a abrir Elyptia no se vuelve a avisar. */
let lastSeen: number | null = null

/**
 * Comprueba si hay recordatorios nuevos en la bandeja y los muestra.
 * `native`: la app de escritorio ya los avisa con notificaciones del sistema (modo local).
 */
export async function checkReminderAlerts(open: (taskId: number) => void, native: boolean) {
  if (native || !('Notification' in window)) return
  const items = await api.inbox(true, 20).catch(() => [])
  const max = Math.max(0, ...items.map((n) => n.notification_id))
  if (lastSeen === null) {
    lastSeen = max
    return
  }
  const fresh = items.filter((n) => n.notification_id > lastSeen! && n.kind === 'reminder')
  lastSeen = Math.max(lastSeen, max)
  if (!browserNotify.value || pushActive.value || Notification.permission !== 'granted') return
  for (const n of fresh) {
    const note = String(n.data?.note ?? '')
    const alert = new Notification(n.task_title ?? 'Recordatorio', { body: note || 'Recordatorio de Elyptia', tag: `elyptia-${n.notification_id}` })
    alert.onclick = () => {
      window.focus()
      if (n.task_id !== null) open(n.task_id)
      alert.close()
    }
  }
}
