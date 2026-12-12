<script setup lang="ts">
// Canales por los que llegan los recordatorios: ntfy, Telegram y notificaciones del navegador.
import { onMounted, ref } from 'vue'
import { Send } from '@lucide/vue'
import { browserNotify } from '@/composables/reminderAlerts'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import type { UserSettings } from '@/lib/types'
import { useSession } from '@/stores/session'

const session = useSession()

const settings = ref<UserSettings>({})
const ntfy = ref('')
const tgToken = ref('')
const tgChat = ref('')
const testing = ref(false)

onMounted(async () => {
  const s = await guard(() => api.settings())
  if (!s) return
  settings.value = s
  ntfy.value = s.ntfy_url ?? ''
  tgChat.value = s.telegram_chat_id ?? ''
})

async function save() {
  const patch: Record<string, unknown> = {
    ntfy_url: ntfy.value.trim() || null,
    telegram_chat_id: tgChat.value.trim() || null,
  }
  // El token solo se envía si se escribe uno nuevo (el guardado se muestra enmascarado).
  if (tgToken.value.trim()) patch.telegram_token = tgToken.value.trim()
  const s = await guard(() => api.updateSettings(patch))
  if (!s) return
  settings.value = s
  tgToken.value = ''
  toast('Ajustes de notificación guardados.')
}

async function forgetTelegram() {
  const s = await guard(() => api.updateSettings({ telegram_token: null, telegram_chat_id: null }))
  if (s) {
    settings.value = s
    tgChat.value = ''
  }
}

async function test() {
  testing.value = true
  const r = await guard(() => api.testNotification())
  testing.value = false
  if (!r) return
  if (!settings.value.ntfy_url && !settings.value.telegram_token_set) toast('No hay ningún canal configurado.', 'error')
  else if (r.ok) toast('Enviado. Comprueba que ha llegado.')
  else toast(r.errors.join(' · '), 'error')
}

async function toggleBrowser(e: Event) {
  const on = (e.target as HTMLInputElement).checked
  if (on && 'Notification' in window && Notification.permission !== 'granted') {
    const p = await Notification.requestPermission()
    if (p !== 'granted') {
      ;(e.target as HTMLInputElement).checked = false
      toast('El navegador no ha dado permiso para mostrar notificaciones.', 'error')
      return
    }
  }
  browserNotify.value = on
}
</script>

<template>
  <section class="card-section">
    <h2>Recordatorios</h2>
    <p class="muted">
      Los recordatorios de las tareas siempre llegan a tu bandeja. Además pueden avisarte por estos canales (el servidor
      los revisa cada 20 segundos).
    </p>

    <h3>En este dispositivo</h3>
    <p v-if="session.local" class="muted">La app de escritorio muestra una notificación del sistema con cada recordatorio.</p>
    <label v-else class="toggle">
      <input type="checkbox" :checked="browserNotify" @change="toggleBrowser" />
      Notificaciones del navegador mientras Orbita esté abierto
    </label>

    <h3>ntfy</h3>
    <p class="muted small">
      Instala la app ntfy en el móvil y suscríbete a un tema difícil de adivinar (o usa tu propio servidor ntfy).
    </p>
    <div class="form-grid">
      <label for="ntfy">Dirección del tema</label>
      <input id="ntfy" v-model="ntfy" placeholder="https://ntfy.sh/orbita-un-tema-secreto" />
    </div>

    <h3>Telegram</h3>
    <p class="muted small">
      Crea un bot con @BotFather, escríbele un mensaje y pon aquí su token y tu chat id (te lo da, por ejemplo, @userinfobot).
    </p>
    <div class="form-grid">
      <label for="tg-token">Token del bot</label>
      <input
        id="tg-token"
        v-model="tgToken"
        type="password"
        autocomplete="off"
        :placeholder="settings.telegram_token_set ? `Guardado (${settings.telegram_token})` : '123456:ABC…'"
      />
      <label for="tg-chat">Chat id</label>
      <input id="tg-chat" v-model="tgChat" placeholder="123456789" />
    </div>

    <div class="inline-form">
      <button class="primary" @click="save">Guardar</button>
      <button class="ghost" :disabled="testing" @click="test"><Send :size="14" />Enviar prueba</button>
      <button v-if="settings.telegram_token_set" class="ghost" @click="forgetTelegram">Olvidar Telegram</button>
    </div>
  </section>
</template>
