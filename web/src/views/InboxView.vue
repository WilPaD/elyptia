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

// ---------- Agrupación por día para que la bandeja sea fácil de recorrer ----------
function dayKey(iso: string): string {
  const d = new Date(iso)
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}
function dateKey(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
}
const todayKey = dateKey(new Date())
const yesterdayKey = (() => {
  const d = new Date()
  d.setDate(d.getDate() - 1)
  return dateKey(d)
})()

function dayLabel(key: string): string {
  if (key === todayKey) return 'Hoy'
  if (key === yesterdayKey) return 'Ayer'
  const [y = 0, m = 1, d = 1] = key.split('-').map(Number)
  const text = new Date(y, m - 1, d).toLocaleDateString('es-ES', {
    weekday: 'long',
    day: 'numeric',
    month: 'long',
    ...(y === new Date().getFullYear() ? {} : { year: 'numeric' }),
  })
  return text.charAt(0).toUpperCase() + text.slice(1)
}
function fmtInboxTime(iso: string): string {
  const d = new Date(iso)
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
}

const groups = computed(() => {
  const map = new Map<string, { key: string; label: string; items: Notification[] }>()
  for (const n of items.value) {
    const key = dayKey(n.created_at)
    if (!map.has(key)) map.set(key, { key, label: dayLabel(key), items: [] })
    map.get(key)!.items.push(n)
  }
  return [...map.values()]
})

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
  <header id="header" data-tauri-drag-region="deep">
    <div id="crumbs"><span class="list-name"><Inbox :size="16" />Bandeja de entrada</span></div>
    <div class="toolbar">
      <div class="tabs compact-tabs">
        <button :class="{ active: onlyUnread }" @click="onlyUnread = true">Sin leer</button>
        <button :class="{ active: !onlyUnread }" @click="onlyUnread = false">Todas</button>
      </div>
      <span v-if="loaded" class="inbox-summary">
        {{ items.length }} {{ items.length === 1 ? 'notificación' : 'notificaciones' }} · {{ unreadIds.length }} sin leer
      </span>
      <div class="spacer" />
      <button class="ghost" :disabled="!unreadIds.length" @click="markAll"><CheckCheck :size="14" />Marcar todo como leído</button>
    </div>
  </header>
  <section id="content">
    <div class="inbox">
      <template v-if="items.length">
        <section v-for="group in groups" :key="group.key" class="inbox-group">
          <h2 class="inbox-day">{{ group.label }} <span class="count">{{ group.items.length }}</span></h2>
          <div class="inbox-list">
            <button
              v-for="n in group.items"
              :key="n.notification_id"
              class="inbox-item"
              :class="{ unread: !n.read, gone: n.task_id === null }"
              @click="open(n)"
            >
              <span class="inbox-state" aria-hidden="true">
                <span v-if="!n.read" class="unread-dot" />
              </span>
              <AvatarBadge :name="n.user_name ?? '?'" :color="colorFor(n.user_name ?? '?')" round />
              <span class="inbox-text">
                <span class="inbox-line">
                  <strong>{{ n.user_name ?? 'Alguien' }}</strong>
                  <span v-if="n.via" class="via">vía {{ n.via }}</span>
                  {{ describeActivity(n) }}
                </span>
                <span class="inbox-task">{{ n.task_title }}</span>
              </span>
              <time class="muted small inbox-date" :datetime="n.created_at" :title="fmtDateTime(n.created_at)">
                {{ fmtInboxTime(n.created_at) }}
              </time>
            </button>
          </div>
        </section>
      </template>
      <div v-if="loaded && !items.length" class="empty">
        <h2>{{ onlyUnread ? 'Todo al día' : 'Sin notificaciones' }}</h2>
        <p>
          Aquí verás lo que hacen tus agentes en tu nombre y los cambios de otras personas en las tareas que tienes
          asignadas o creaste.
        </p>
        <button v-if="onlyUnread" class="ghost" @click="onlyUnread = false">Ver todas las notificaciones</button>
      </div>
    </div>
  </section>
</template>
