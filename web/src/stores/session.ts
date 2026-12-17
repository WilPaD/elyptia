import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { api } from '@/lib/api'
import { clearOffline } from '@/lib/offline'
import { restoreActiveWorkspace, setActiveWorkspaceId } from '@/lib/workspaceContext'
import type { User } from '@/lib/types'

/** Sesión del usuario: si hay que configurar el servidor, quién ha entrado, modo local. */
export const useSession = defineStore('session', () => {
  const loaded = ref(false)
  const needsSetup = ref(false)
  /** App de escritorio "en este equipo": sin contraseña ni cierre de sesión. */
  const local = ref(false)
  const user = ref<User | null>(null)

  const authenticated = computed(() => user.value !== null)

  async function load() {
    const s = await api.authStatus()
    needsSetup.value = s.needs_setup
    local.value = s.local
    user.value = s.user
    if (s.user) restoreActiveWorkspace(s.user.id)
    else setActiveWorkspaceId(null)
    loaded.value = true
  }

  async function login(username: string, password: string) {
    user.value = await api.login({ username, password })
    restoreActiveWorkspace(user.value.id)
    needsSetup.value = false
  }

  /** Tras aceptar una invitación creando la cuenta: ya hay sesión. */
  function signedIn(u: User) {
    user.value = u
    restoreActiveWorkspace(u.id)
    needsSetup.value = false
  }

  async function setup(body: { code: string; username: string; name: string; password: string }) {
    user.value = await api.setup(body)
    restoreActiveWorkspace(user.value.id)
    needsSetup.value = false
  }

  async function logout() {
    try {
      await api.logout()
    } finally {
      user.value = null
      // Nada de esta cuenta se queda guardado en el dispositivo.
      await clearOffline()
    }
  }

  /** La sesión ya no es válida (caducó o se cerró desde otro dispositivo). */
  function expire() {
    user.value = null
  }

  return { loaded, needsSetup, local, user, authenticated, load, login, setup, logout, expire, signedIn }
})
