import { createRouter, createWebHistory } from 'vue-router'
import MainView from '@/views/MainView.vue'
import { useSession } from '@/stores/session'

declare module 'vue-router' {
  interface RouteMeta {
    /** Accesible sin sesión (login, configuración inicial). */
    public?: boolean
    /** Sin barra lateral (ventana de captura rápida). */
    bare?: boolean
  }
}

// La tarea abierta va en la query (`?task=12`) para que el enlace se pueda compartir.
export const router = createRouter({
  history: createWebHistory(),
  routes: [
    { path: '/', name: 'home', component: MainView },
    { path: '/l/:listId(-?\\d+)/:view(list|board|table|calendar|gantt)?', name: 'list', component: MainView },
    { path: '/d/:docId(-?\\d+)', name: 'doc', component: () => import('@/views/DocView.vue') },
    {
      path: '/s/:spaceId(-?\\d+)/:tab(dashboards|docs|sprints|automations|templates|members|settings)?',
      name: 'space',
      component: () => import('@/views/SpaceView.vue'),
    },
    { path: '/capture', name: 'capture', component: () => import('@/views/CaptureView.vue'), meta: { bare: true } },
    { path: '/capture/done', name: 'capture-done', component: () => import('@/views/CaptureView.vue'), meta: { bare: true } },
    { path: '/inbox', name: 'inbox', component: () => import('@/views/InboxView.vue') },
    { path: '/settings/:section?', name: 'settings', component: () => import('@/views/SettingsView.vue') },
    { path: '/login', name: 'login', component: () => import('@/views/LoginView.vue'), meta: { public: true } },
    { path: '/setup', name: 'setup', component: () => import('@/views/SetupView.vue'), meta: { public: true } },
    // Invitación: con o sin sesión.
    { path: '/invitar/:token', name: 'invite', component: () => import('@/views/InviteView.vue'), meta: { public: true, any: true, bare: true } },
    { path: '/:pathMatch(.*)*', redirect: '/' },
  ],
})

router.beforeEach(async (to) => {
  const session = useSession()
  if (!session.loaded) {
    try {
      await session.load()
    } catch {
      // Servidor no disponible: se muestra el login, que informará del error al intentarlo.
    }
  }
  if (session.needsSetup) return to.name === 'setup' ? true : { name: 'setup' }
  if (to.name === 'setup') return { name: 'home' }
  if (!session.authenticated && !to.meta.public) {
    return { name: 'login', query: to.fullPath === '/' ? {} : { next: to.fullPath } }
  }
  if (session.authenticated && to.meta.public && !to.meta.any) return { name: 'home' }
  return true
})
