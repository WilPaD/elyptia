<script setup lang="ts">
import { ref } from 'vue'
import { useRouter } from 'vue-router'
import markDark from '@assets/mark-icon-dark.svg'
import markLight from '@assets/mark-icon-light.svg'
import { usePrefs } from '@/stores/prefs'
import { useSession } from '@/stores/session'

const session = useSession()
const prefs = usePrefs()
const router = useRouter()

const code = ref('')
const name = ref('')
const username = ref('')
const password = ref('')
const error = ref<string | null>(null)
const busy = ref(false)

// Propone un usuario a partir del nombre mientras no se haya tocado.
const usernameTouched = ref(false)
function onName() {
  if (!usernameTouched.value) {
    username.value = name.value
      .normalize('NFD')
      .replace(/[̀-ͯ]/g, '')
      .toLowerCase()
      .replace(/[^a-z0-9_.-]+/g, '')
      .slice(0, 32)
  }
}

async function submit() {
  error.value = null
  busy.value = true
  try {
    await session.setup({ code: code.value, name: name.value, username: username.value, password: password.value })
    await router.replace({ name: 'home' })
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="auth-page" data-tauri-drag-region>
    <form class="auth-card" @submit.prevent="submit">
      <img class="auth-logo" :src="prefs.isDark ? markDark : markLight" alt="" />
      <h1>Configura Elyptia</h1>
      <p class="muted">
        Crea la cuenta de este servidor. El <strong>código de configuración</strong> aparece en el registro
        del servidor (la terminal o <code>docker logs</code>).
      </p>
      <label>
        Código de configuración
        <input v-model="code" required autocomplete="off" placeholder="XXXX-XXXX-XXXX" class="mono" />
      </label>
      <label>
        Tu nombre
        <input v-model="name" required autocomplete="name" @input="onName" />
      </label>
      <label>
        Usuario
        <input
          v-model="username"
          required
          autocomplete="username"
          pattern="[a-zA-Z0-9_.\-]{2,32}"
          title="2-32 caracteres: letras, números, '.', '_' o '-'"
          @input="usernameTouched = true"
        />
      </label>
      <label>
        Contraseña
        <input v-model="password" type="password" required minlength="8" autocomplete="new-password" />
        <span class="hint">Al menos 8 caracteres.</span>
      </label>
      <p v-if="error" class="form-error" role="alert">{{ error }}</p>
      <button class="primary wide" :disabled="busy">Crear cuenta</button>
    </form>
  </div>
</template>
