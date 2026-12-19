<script setup lang="ts">
import { ref } from 'vue'
import { Check, Moon, Sun } from '@lucide/vue'
import { openOnboarding } from '@/composables/onboarding'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import { THEMES, usePrefs } from '@/stores/prefs'
import { useSession } from '@/stores/session'

const session = useSession()
const prefs = usePrefs()
const name = ref(session.user?.name ?? '')
const current = ref('')
const next = ref('')
const repeat = ref('')
const pwError = ref<string | null>(null)

async function saveName() {
  const user = await guard(() => api.updateMe({ name: name.value }))
  if (user) {
    session.user = user
    toast('Nombre guardado')
  }
}

async function changePassword() {
  pwError.value = null
  if (next.value !== repeat.value) {
    pwError.value = 'Las contraseñas nuevas no coinciden'
    return
  }
  try {
    await api.changePassword({ current: current.value, new: next.value })
    current.value = next.value = repeat.value = ''
    toast('Contraseña cambiada. Se cerraron tus otras sesiones.')
  } catch (e) {
    pwError.value = e instanceof Error ? e.message : String(e)
  }
}
</script>

<template>
  <section class="card-section">
    <h2>Perfil</h2>
    <p class="muted">Tu nombre aparece en las tareas y comentarios que creas, también los que hacen tus agentes.</p>
    <form class="inline-form" @submit.prevent="saveName">
      <label>
        Nombre
        <input v-model="name" required />
      </label>
      <label>
        Usuario
        <input :value="session.user?.username" disabled />
      </label>
      <button class="primary" :disabled="!name.trim() || name === session.user?.name">Guardar</button>
    </form>
  </section>

  <section class="card-section">
    <h2>Apariencia</h2>
    <p class="muted">Elige el modo y el tema. Cada tema tiene versión clara y oscura; se recuerda en este dispositivo.</p>
    <div class="theme-mode-toggle" role="group" aria-label="Modo de color">
      <button
        type="button"
        :class="{ active: prefs.mode === 'light' }"
        :aria-pressed="prefs.mode === 'light'"
        @click="prefs.setMode('light')"
      >
        <Sun :size="14" />Claro
      </button>
      <button
        type="button"
        :class="{ active: prefs.mode === 'dark' }"
        :aria-pressed="prefs.mode === 'dark'"
        @click="prefs.setMode('dark')"
      >
        <Moon :size="14" />Oscuro
      </button>
    </div>
    <div class="theme-grid" role="group" aria-label="Tema de la interfaz">
      <button
        v-for="t in THEMES"
        :key="t.id"
        type="button"
        class="theme-option"
        :class="{ active: prefs.palette === t.id }"
        :aria-pressed="prefs.palette === t.id"
        @click="prefs.setPalette(t.id)"
      >
        <span
          class="theme-preview"
          aria-hidden="true"
          :style="{
            '--pv-bg': t.swatches[prefs.mode][0],
            '--pv-rail': t.swatches[prefs.mode][1],
            '--pv-accent': t.swatches[prefs.mode][2],
            '--pv-line': t.swatches[prefs.mode][3],
          }"
        >
          <span class="tprev-main"><i /><i /><i /></span>
        </span>
        <span class="theme-option-foot">
          <span>{{ t.label }}</span>
          <Check v-if="prefs.palette === t.id" :size="14" />
        </span>
      </button>
    </div>
  </section>

  <section class="card-section">
    <h2>Contraseña</h2>
    <p v-if="session.local" class="muted">
      En el modo <strong>en este equipo</strong> la app entra sola y no necesitas contraseña. Si más adelante
      llevas tus datos a un servidor, la pondrás allí.
    </p>
    <form v-else class="stack-form" @submit.prevent="changePassword">
      <label>
        Contraseña actual
        <input v-model="current" type="password" required autocomplete="current-password" />
      </label>
      <label>
        Nueva contraseña
        <input v-model="next" type="password" required minlength="8" autocomplete="new-password" />
      </label>
      <label>
        Repite la nueva
        <input v-model="repeat" type="password" required minlength="8" autocomplete="new-password" />
      </label>
      <p v-if="pwError" class="form-error" role="alert">{{ pwError }}</p>
      <div><button class="primary">Cambiar contraseña</button></div>
    </form>
  </section>

  <section class="card-section">
    <h2>Introducción</h2>
    <p class="muted">Un repaso rápido de lo que puedes hacer con Elyptia.</p>
    <div><button class="ghost" @click="openOnboarding">Ver la introducción</button></div>
  </section>
</template>
