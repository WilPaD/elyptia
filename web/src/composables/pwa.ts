// App instalable (PWA): registro del service worker, aviso de versión nueva y botón de instalar.
import { ref } from 'vue'
import { toast } from './toast'

/** El navegador ofrece instalar la app (Chrome, Edge, Android). */
export const canInstall = ref(false)
/** Hay una versión nueva lista: se activa al recargar. */
export const updateReady = ref(false)

interface InstallPrompt extends Event {
  prompt(): Promise<void>
  userChoice: Promise<{ outcome: 'accepted' | 'dismissed' }>
}
let deferred: InstallPrompt | null = null
let waiting: ServiceWorker | null = null

export function setupPwa() {
  window.addEventListener('beforeinstallprompt', (e) => {
    e.preventDefault()
    deferred = e as InstallPrompt
    canInstall.value = true
  })
  window.addEventListener('appinstalled', () => {
    canInstall.value = false
    deferred = null
  })
  // Solo en la compilación (en desarrollo, Vite sirve los archivos al vuelo).
  if (!import.meta.env.PROD || !('serviceWorker' in navigator)) return
  window.addEventListener('load', async () => {
    try {
      const reg = await navigator.serviceWorker.register('/sw.js')
      const watch = (sw: ServiceWorker | null) => {
        sw?.addEventListener('statechange', () => {
          if (sw.state === 'installed' && navigator.serviceWorker.controller) {
            waiting = sw
            updateReady.value = true
          }
        })
      }
      if (reg.waiting && navigator.serviceWorker.controller) {
        waiting = reg.waiting
        updateReady.value = true
      }
      reg.addEventListener('updatefound', () => watch(reg.installing))
      // Busca versiones nuevas de vez en cuando (la app suele quedarse abierta).
      setInterval(() => void reg.update().catch(() => {}), 60 * 60 * 1000)
    } catch {
      // Sin service worker (p. ej. algunas vistas web de escritorio): la app funciona igual.
    }
  })
  let reloading = false
  navigator.serviceWorker.addEventListener('controllerchange', () => {
    if (reloading || !updateReady.value) return
    reloading = true
    location.reload()
  })
}

export async function promptInstall() {
  if (!deferred) return
  await deferred.prompt()
  const { outcome } = await deferred.userChoice
  if (outcome === 'accepted') toast('Elyptia se ha instalado como app.')
  deferred = null
  canInstall.value = false
}

/** Activa la versión nueva (recarga la página). */
export function applyUpdate() {
  if (waiting) waiting.postMessage('skip-waiting')
  else location.reload()
}
