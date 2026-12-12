<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { CheckCheck, Inbox } from '@lucide/vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import { useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import { describeActivity } from '@/lib/activityText'
import { api } from '@/lib/api'
import { colorFor, fmtDateTime } from '@/lib/format'
import type { Notification } from '@/lib/types'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const { openTask } = useTaskNav()

const items = ref<Notification[]>([])
const onlyUnread = ref(true)
const loaded = ref(false)

async function load() {
  items.value = (await guard(() => api.inbox(onlyUnread.value, 200))) ?? items.value
  loaded.value = true
}

onMounted(load)
watch(onlyUnread, load)
// Llegan notificaciones nuevas mientras está abierta
watch(() => ws.unread, load)

const unreadIds = computed(() => items.value.filter((n) => !n.read).map((n) => n.notification_id))

async function open(n: Notification) {
  if (!n.read) {
    await guard(() => api.markRead([n.notification_id]))
    n.read = true
    void ws.loadUnread()
  }
  if (n.task_id !== null) openTask(n.task_id)
}

async function markAll() {
  await guard(() => api.markRead())
  await ws.loadUnread()
  await load()
}
</script>

<template>
  <header id="header">
    <div id="crumbs"><span class="list-name"><Inbox :size="16" />Bandeja de entrada</span></div>
    <div class="toolbar">
      <div class="tabs compact-tabs">
        <button :class="{ active: onlyUnread }" @click="onlyUnread = true">Sin leer</button>
        <button :class="{ active: !onlyUnread }" @click="onlyUnread = false">Todas</button>
      </div>
      <div class="spacer" />
      <button class="ghost" :disabled="!unreadIds.length" @click="markAll"><CheckCheck :size="14" />Marcar todo como leído</button>
    </div>
  </header>
  <section id="content">
    <div class="inbox">
      <button
        v-for="n in items"
        :key="n.notification_id"
        class="inbox-item"
        :class="{ unread: !n.read, gone: n.task_id === null }"
        @click="open(n)"
      >
        <AvatarBadge :name="n.user_name ?? '?'" :color="colorFor(n.user_name ?? '?')" round />
        <span class="inbox-text">
          <span class="inbox-line">
            <strong>{{ n.user_name ?? 'Alguien' }}</strong>
            <span v-if="n.via" class="via">vía {{ n.via }}</span>
            {{ describeActivity(n) }}
          </span>
          <span class="inbox-task">{{ n.task_title }}</span>
        </span>
        <span class="muted small inbox-date">{{ fmtDateTime(n.created_at) }}</span>
        <span v-if="!n.read" class="unread-dot" aria-label="Sin leer" />
      </button>
      <div v-if="loaded && !items.length" class="empty">
        <h2>{{ onlyUnread ? 'Todo al día' : 'Sin notificaciones' }}</h2>
        <p>
          Aquí verás lo que hacen tus agentes en tu nombre y los cambios de otras personas en las tareas que tienes
          asignadas o creaste.
        </p>
      </div>
    </div>
  </section>
</template>
