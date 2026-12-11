<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { LogOut } from '@lucide/vue'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import { describeUserAgent, fmtDateTime } from '@/lib/format'
import type { SessionInfo } from '@/lib/types'

const sessions = ref<SessionInfo[]>([])

onMounted(load)

async function load() {
  sessions.value = (await guard(() => api.sessions())) ?? sessions.value
}

async function close(s: SessionInfo) {
  await guard(() => api.deleteSession(s.id))
  await load()
}

async function closeOthers() {
  const r = await guard(() => api.logoutOthers())
  if (r) toast(r.closed === 1 ? 'Se cerró 1 sesión' : `Se cerraron ${r.closed} sesiones`)
  await load()
}
</script>

<template>
  <section class="card-section">
    <h2>Sesiones abiertas</h2>
    <p class="muted">Navegadores y apps con tu cuenta iniciada. Cierra las que no reconozcas.</p>
    <table class="simple-table">
      <thead>
        <tr><th>Dispositivo</th><th>Inició</th><th>Último uso</th><th /></tr>
      </thead>
      <tbody>
        <tr v-for="s in sessions" :key="s.id">
          <td>
            {{ describeUserAgent(s.user_agent) }}
            <span v-if="s.current" class="badge">Esta</span>
          </td>
          <td>{{ fmtDateTime(s.created_at) }}</td>
          <td>{{ fmtDateTime(s.last_seen_at) }}</td>
          <td class="right">
            <button v-if="!s.current" class="icon-btn danger" title="Cerrar sesión" @click="close(s)">
              <LogOut :size="14" />
            </button>
          </td>
        </tr>
      </tbody>
    </table>
    <div v-if="sessions.length > 1" class="actions">
      <button class="ghost" @click="closeOthers"><LogOut :size="14" />Cerrar las demás</button>
    </div>
  </section>
</template>
