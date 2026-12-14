// Service worker de Elyptia (lo genera la compilación a partir de web/sw.template.js).
// - La aplicación (HTML, JS, CSS, iconos) se guarda al instalar: abre sin conexión.
// - La API no pasa por aquí: los datos sin conexión los gestiona la propia app (IndexedDB).
const VERSION = '__VERSION__'
const PRECACHE = __PRECACHE__
const CACHE = `elyptia-${VERSION}`

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches.open(CACHE).then((cache) => cache.addAll(PRECACHE)),
  )
})

self.addEventListener('activate', (event) => {
  event.waitUntil(
    (async () => {
      for (const key of await caches.keys()) {
        // También las del nombre anterior del proyecto («orbita-…»).
        if ((key.startsWith('elyptia-') || key.startsWith('orbita-')) && key !== CACHE) await caches.delete(key)
      }
      await self.clients.claim()
    })(),
  )
})

// La página pide activar la versión nueva cuando el usuario quiere.
self.addEventListener('message', (event) => {
  if (event.data === 'skip-waiting') self.skipWaiting()
})

self.addEventListener('fetch', (event) => {
  const req = event.request
  const url = new URL(req.url)
  if (req.method !== 'GET' || url.origin !== self.location.origin) return
  if (url.pathname.startsWith('/api/') || url.pathname === '/mcp') return

  // Páginas: primero la red (para tener siempre la última), si no, la guardada.
  if (req.mode === 'navigate') {
    event.respondWith(
      (async () => {
        try {
          const res = await fetch(req)
          return res
        } catch {
          const cache = await caches.open(CACHE)
          return (await cache.match('/index.html')) || Response.error()
        }
      })(),
    )
    return
  }

  // Archivos con hash, iconos y demás: de la caché, y si no está, de la red (y se guarda).
  event.respondWith(
    (async () => {
      const cache = await caches.open(CACHE)
      const hit = await cache.match(req)
      if (hit) return hit
      const res = await fetch(req)
      if (res.ok && (url.pathname.startsWith('/assets/') || url.pathname.startsWith('/icons/'))) {
        cache.put(req, res.clone())
      }
      return res
    })(),
  )
})

// ---------- Notificaciones push ----------

self.addEventListener('push', (event) => {
  let data = {}
  try {
    data = event.data ? event.data.json() : {}
  } catch {
    data = { body: event.data ? event.data.text() : '' }
  }
  event.waitUntil(
    self.registration.showNotification(data.title || 'Elyptia', {
      body: data.body || '',
      icon: '/icons/icon-192.png',
      badge: '/icons/maskable-192.png',
      tag: data.tag || undefined,
      data: { url: data.url || '/' },
    }),
  )
})

// Al pulsar el aviso: a una ventana abierta de Elyptia (si hay) o a una nueva.
self.addEventListener('notificationclick', (event) => {
  event.notification.close()
  const url = new URL(event.notification.data?.url || '/', self.location.origin).href
  event.waitUntil(
    (async () => {
      const windows = await self.clients.matchAll({ type: 'window', includeUncontrolled: true })
      for (const w of windows) {
        if (new URL(w.url).origin === self.location.origin && 'focus' in w) {
          await w.focus()
          if ('navigate' in w) await w.navigate(url)
          return
        }
      }
      await self.clients.openWindow(url)
    })(),
  )
})
