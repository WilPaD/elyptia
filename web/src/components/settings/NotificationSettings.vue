<script setup lang="ts">
// Canales por los que llegan los recordatorios: ntfy, Telegram y notificaciones del navegador.
import { onMounted, ref } from 'vue'
import { Send, Smartphone, Trash2 } from '@lucide/vue'
import { disablePush, enablePush, pushActive, pushSupported, refreshPush } from '@/composables/push'
import { describeUserAgent, fmtDateTime } from '@/lib/format'
import type { PushDevice } from '@/lib/types'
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
const devices = ref<PushDevice[]>([])
const pushBusy = ref(false)

async function loadDevices() {
  devices.value = (await guard(() => api.pushDevices())) ?? []
}

async function togglePush(e: Event) {
  const on = (e.target as HTMLInputElement).checked
  pushBusy.value = true
  const error = on ? await enablePush().catch((err: unknown) => String(err)) : (await disablePush(), null)
  pushBusy.value = false
  if (error) {
    ;(e.target as HTMLInputElement).checked = false
    toast(error, 'error')
  }
  await loadDevices()
}

async function removeDevice(d: PushDevice) {
  await guard(() => api.removePushDevice(d.id))
  await refreshPush()
  await loadDevices()
}

onMounted(async () => {
  void refreshPush().then(loadDevices)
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
  if (!settings.value.ntfy_url && !settings.value.telegram_token_set && !r.push_devices) toast('No hay ningún canal configurado.', 'error')
  else if (r.ok) toast(r.push_devices ? `Enviado (también a ${r.push_devices} ${r.push_devices === 1 ? 'dispositivo' : 'dispositivos'} por push). Comprueba que ha llegado.` : 'Enviado. Comprueba que ha llegado.')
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
    <template v-else>
      <label v-if="pushSupported" class="toggle">
        <input type="checkbox" :checked="pushActive" :disabled="pushBusy" @change="togglePush" />
        Notificaciones push en este dispositivo (llegan aunque Elyptia esté cerrada; también en el móvil con la app instalada)
      </label>
      <label v-if="!pushActive" class="toggle">
        <input type="checkbox" :checked="browserNotify" @change="toggleBrowser" />
        Notificaciones del navegador mientras Elyptia esté abierto
      </label>
      <div v-if="devices.length" class="push-devices">
        <p class="muted small">Dispositivos con notificaciones push:</p>
        <div v-for="d in devices" :key="d.id" class="push-device">
          <Smartphone :size="14" />
          <span>{{ describeUserAgent(d.user_agent) }}</span>
          <span class="muted small">{{ d.last_ok_at ? `último aviso ${fmtDateTime(d.last_ok_at)}` : `desde ${fmtDateTime(d.created_at)}` }}</span>
          <button class="icon-btn danger" title="Quitar este dispositivo" @click="removeDevice(d)"><Trash2 :size="13" /></button>
        </div>
      </div>
    </template>

    <h3>ntfy</h3>
    <p class="muted small">
      Instala la app ntfy en el móvil y suscríbete a un tema difícil de adivinar (o usa tu propio servidor ntfy).
    </p>
    <div class="form-grid">
      <label for="ntfy">Dirección del tema</label>
      <input id="ntfy" v-model="ntfy" placeholder="https://ntfy.sh/elyptia-un-tema-secreto" />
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
