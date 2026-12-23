<script setup lang="ts">
import { ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import markDark from '@assets/mark-icon-dark.svg'
import markLight from '@assets/mark-icon-light.svg'
import { usePrefs } from '@/stores/prefs'
import { useSession } from '@/stores/session'

const session = useSession()
const prefs = usePrefs()
const route = useRoute()
const router = useRouter()

const username = ref('')
const password = ref('')
const error = ref<string | null>(null)
const busy = ref(false)

function nextPath(): string {
  const n = route.query.next
  const s = Array.isArray(n) ? n[0] : n
  return typeof s === 'string' && s.startsWith('/') && !s.startsWith('//') ? s : '/'
}

async function submit() {
  error.value = null
  busy.value = true
  try {
    await session.login(username.value, password.value)
    await router.replace(nextPath())
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
    password.value = ''
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="auth-page" data-tauri-drag-region>
    <form class="auth-card" @submit.prevent="submit">
      <img class="auth-logo" :src="prefs.isDark ? markDark : markLight" alt="" />
      <h1>Entrar en Elyptia</h1>
      <p class="hint center">Proyectos, tareas y agentes en un mismo lugar.</p>
      <label>
        Usuario
        <input v-model="username" required autocomplete="username" autofocus />
      </label>
      <label>
        Contraseña
        <input v-model="password" type="password" required autocomplete="current-password" />
      </label>
      <p v-if="error" class="form-error" role="alert">{{ error }}</p>
      <button class="primary wide" :disabled="busy">Entrar</button>
      <p class="hint center auth-help">
        ¿Olvidaste la contraseña? En el servidor:
        <code>elyptia-server user passwd &lt;usuario&gt;</code>
      </p>
    </form>
  </div>
</template>
