<script setup lang="ts">
// Invitación a un espacio por enlace. Con sesión: unirse. Sin ella: crear la cuenta (o reclamar
// la de una persona importada, con sus tareas) y entrar.
import { computed, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import markDark from '@assets/mark-icon-dark.svg'
import markLight from '@assets/mark-icon-light.svg'
import { api } from '@/lib/api'
import { fmtDateTime } from '@/lib/format'
import type { InviteInfo } from '@/lib/types'
import { usePrefs } from '@/stores/prefs'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const route = useRoute()
const router = useRouter()
const session = useSession()
const prefs = usePrefs()
const ws = useWorkspace()

const token = computed(() => String(route.params.token))
const info = ref<InviteInfo | null>(null)
const loadError = ref<string | null>(null)
const name = ref('')
const username = ref('')
const password = ref('')
const error = ref<string | null>(null)
const busy = ref(false)

onMounted(async () => {
  try {
    info.value = await api.inviteInfo(token.value)
    if (info.value.person_name) name.value = info.value.person_name
  } catch (e) {
    loadError.value = e instanceof Error ? e.message : String(e)
  }
})

const roleLabel = computed(
  () =>
    ({ owner: 'propietario', admin: 'administrador', member: 'miembro', editor: 'editor' })[info.value?.role ?? 'member'] ??
    info.value?.role,
)

async function accept() {
  error.value = null
  busy.value = true
  try {
    const r = session.authenticated
      ? await api.acceptInvite(token.value)
      : await api.acceptInvite(token.value, { name: name.value, username: username.value, password: password.value })
    if (session.authenticated) {
      session.signedIn(r.user)
      await ws.enterWorkspace(r.workspace_id, r.user.id)
    } else {
      ws.preferWorkspace(r.workspace_id)
      session.signedIn(r.user)
    }
    await router.replace(r.space_id ? { name: 'space', params: { spaceId: r.space_id } } : { name: 'home' })
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="auth-page" data-tauri-drag-region>
    <form class="auth-card" @submit.prevent="accept">
      <img class="auth-logo" :src="prefs.isDark ? markDark : markLight" alt="" />
      <template v-if="loadError">
        <h1>Invitación no válida</h1>
        <p class="form-error" role="alert">{{ loadError }}</p>
        <RouterLink :to="{ name: 'home' }" class="center">Ir a Elyptia</RouterLink>
      </template>
      <template v-else-if="info">
        <h1>Únete a «{{ info.workspace_name }}»</h1>
        <p class="muted center">
          <template v-if="info.invited_by">{{ info.invited_by }} te invita</template><template v-else>Te invitan</template>
          como {{ roleLabel }}.
          <template v-if="info.role === 'member' && info.all_spaces">Tendrás acceso a todos los espacios.</template>
          <template v-else-if="info.role === 'member' && info.space_names.length">
            Tendrás acceso a: {{ info.space_names.join(', ') }}.
          </template>
          El enlace caduca el {{ fmtDateTime(info.expires_at) }}.
        </p>
        <template v-if="session.authenticated">
          <p v-if="info.person_name" class="hint center">
            Las tareas, el tiempo y los comentarios de <strong>{{ info.person_name }}</strong> pasarán a tu cuenta
            ({{ session.user?.name }}).
          </p>
          <p v-else class="hint center">Entrarás con tu cuenta, {{ session.user?.name }}.</p>
        </template>
        <template v-else>
          <p v-if="info.person_name" class="hint center">
            Esta invitación es para <strong>{{ info.person_name }}</strong>: al crear tu acceso conservas sus tareas,
            tiempo y comentarios.
          </p>
          <label>
            Nombre
            <input v-model="name" required autocomplete="name" />
          </label>
          <label>
            Usuario
            <input v-model="username" required autocomplete="username" placeholder="p. ej. ana.perez" />
          </label>
          <label>
            Contraseña
            <input v-model="password" type="password" required minlength="8" autocomplete="new-password" />
          </label>
        </template>
        <p v-if="error" class="form-error" role="alert">{{ error }}</p>
        <button class="primary wide" :disabled="busy">{{ session.authenticated ? 'Unirme' : 'Crear mi cuenta y entrar' }}</button>
        <p v-if="!session.authenticated" class="hint center">
          ¿Ya tienes cuenta? <RouterLink :to="{ name: 'login', query: { next: route.fullPath } }">Entra</RouterLink> y vuelve a abrir el enlace.
        </p>
      </template>
      <p v-else class="muted center">Cargando…</p>
    </form>
  </div>
</template>
