// Notificaciones push en este dispositivo (llegan aunque Elyptia esté cerrada).
import { ref } from 'vue'
import { api } from '@/lib/api'

export const pushSupported = typeof window !== 'undefined' && 'serviceWorker' in navigator && 'PushManager' in window && 'Notification' in window
/** Este navegador está suscrito. */
export const pushActive = ref(false)

/** "BEl6…" (base64url) → bytes, como pide `applicationServerKey`. */
export function base64UrlToBytes(b64: string): Uint8Array<ArrayBuffer> {
  const pad = '='.repeat((4 - (b64.length % 4)) % 4)
  const raw = atob((b64 + pad).replace(/-/g, '+').replace(/_/g, '/'))
  const out = new Uint8Array(new ArrayBuffer(raw.length))
  for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i)
  return out
}

async function registration(): Promise<ServiceWorkerRegistration | null> {
  if (!pushSupported) return null
  return (await navigator.serviceWorker.getRegistration()) ?? null
}

/** Mira si este navegador ya está suscrito (y se lo recuerda al servidor). */
export async function refreshPush() {
  const reg = await registration()
  const sub = await reg?.pushManager.getSubscription()
  pushActive.value = !!sub
  if (sub) await api.addPushSubscription(sub.toJSON()).catch(() => {})
}

export async function enablePush(): Promise<string | null> {
  const reg = await registration()
  if (!reg) return 'Este navegador no admite notificaciones push (o la app no está instalada desde HTTPS).'
  if ((await Notification.requestPermission()) !== 'granted') return 'No has dado permiso para mostrar notificaciones.'
  const { public_key } = await api.pushKey()
  let sub = await reg.pushManager.getSubscription()
  // Si se suscribió con otra clave (otro servidor), se rehace.
  if (sub && sub.options.applicationServerKey) {
    const current = new Uint8Array(sub.options.applicationServerKey)
    const wanted = base64UrlToBytes(public_key)
    if (current.length !== wanted.length || current.some((b, i) => b !== wanted[i])) {
      await sub.unsubscribe()
      sub = null
    }
  }
  sub ??= await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: base64UrlToBytes(public_key) })
  await api.addPushSubscription(sub.toJSON())
  pushActive.value = true
  return null
}

export async function disablePush() {
  const reg = await registration()
  const sub = await reg?.pushManager.getSubscription()
  if (sub) {
    await api.removePushSubscription(sub.endpoint).catch(() => {})
    await sub.unsubscribe()
  }
  pushActive.value = false
}
