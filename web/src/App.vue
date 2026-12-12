<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Menu } from '@lucide/vue'
import AppSidebar from '@/components/AppSidebar.vue'
import CommandPalette from '@/components/CommandPalette.vue'
import TaskModal from '@/components/task/TaskModal.vue'
import AppDialog from '@/components/ui/AppDialog.vue'
import { dialogState } from '@/composables/dialog'
import { dragging, useTaskNav } from '@/composables/navigation'
import { openPalette, paletteOpen } from '@/composables/palette'
import { checkReminderAlerts } from '@/composables/reminderAlerts'
import { guard, toast, toastKind, toastMessage } from '@/composables/toast'
import { onUnauthorized } from '@/lib/api'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const session = useSession()
const router = useRouter()
const route = useRoute()
const { openTaskId, closeTask, openTask } = useTaskNav()

// Recordatorios nuevos → notificación del navegador (si está activada).
watch(
  () => ws.unread,
  () => {
    if (!route.meta.bare) void checkReminderAlerts(openTask, session.local)
  },
  { immediate: true },
)

/** Barra lateral desplegada (solo en pantallas estrechas). */
const sidebarOpen = ref(false)
watch(() => route.fullPath, () => (sidebarOpen.value = false))

/** No recargar mientras el usuario escribe, arrastra o tiene un diálogo abierto. */
function isBusy(): boolean {
  if (dialogState.open || dragging.value || paletteOpen.value) return true
  const a = document.activeElement
  return !!a && a.id !== 'search' && a.matches('input, textarea, select')
}

// La sesión caducó o se cerró desde otro dispositivo.
onUnauthorized(() => {
  if (!session.authenticated) return
  session.expire()
  toast('Tu sesión ha terminado. Vuelve a entrar.', 'error')
  void router.push({ name: 'login', query: { next: router.currentRoute.value.fullPath } })
})

// Carga los datos al entrar y los olvida al salir.
watch(
  () => session.user?.id ?? null,
  async (id) => {
    if (id === null) {
      ws.reset()
      return
    }
    await guard(() => ws.loadTree())
    await Promise.all([guard(() => ws.loadTimer()), guard(() => ws.loadUnread()), guard(() => ws.loadDocs())])
    ws.startSync(isBusy)
  },
  { immediate: true },
)

// Ctrl/⌘ K abre la paleta desde cualquier sitio.
function onKey(e: KeyboardEvent) {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k' && session.authenticated) {
    e.preventDefault()
    if (paletteOpen.value) paletteOpen.value = false
    else openPalette()
  }
}
onMounted(() => document.addEventListener('keydown', onKey))
onBeforeUnmount(() => document.removeEventListener('keydown', onKey))
</script>

<template>
  <div v-if="session.authenticated && !route.meta.bare" class="shell" :class="{ 'sidebar-open': sidebarOpen }">
    <AppSidebar @navigate="sidebarOpen = false" />
    <div class="sidebar-backdrop" @click="sidebarOpen = false" />
    <main id="main">
      <button class="icon-btn mobile-menu" aria-label="Menú" @click="sidebarOpen = true"><Menu :size="18" /></button>
      <RouterView />
    </main>
  </div>
  <RouterView v-else />
  <TaskModal v-if="session.authenticated && openTaskId !== null" :task-id="openTaskId" @close="closeTask" />
  <CommandPalette v-if="paletteOpen" />
  <AppDialog />
  <div v-if="toastMessage" id="toast" :class="toastKind" role="status">{{ toastMessage }}</div>
</template>
