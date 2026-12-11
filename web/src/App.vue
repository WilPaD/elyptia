<script setup lang="ts">
import { watch } from 'vue'
import { useRouter } from 'vue-router'
import AppSidebar from '@/components/AppSidebar.vue'
import TaskModal from '@/components/task/TaskModal.vue'
import AppDialog from '@/components/ui/AppDialog.vue'
import { dialogState } from '@/composables/dialog'
import { dragging, useTaskNav } from '@/composables/navigation'
import { guard, toast, toastKind, toastMessage } from '@/composables/toast'
import { onUnauthorized } from '@/lib/api'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const session = useSession()
const router = useRouter()
const { openTaskId, closeTask } = useTaskNav()

/** No recargar mientras el usuario escribe, arrastra o tiene un diálogo abierto. */
function isBusy(): boolean {
  if (dialogState.open || dragging.value) return true
  const a = document.activeElement
  return !!a && a.id !== 'search' && a.matches('input, textarea, select')
}

// La sesión caducó o se cerró desde otro dispositivo.
onUnauthorized(() => {
  if (!session.authenticated) return
  session.expire()
  toast('Tu sesión ha terminado. Vuelve a entrar.')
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
    ws.startSync(isBusy)
  },
  { immediate: true },
)
</script>

<template>
  <div v-if="session.authenticated" class="shell">
    <AppSidebar />
    <main id="main">
      <RouterView />
    </main>
  </div>
  <RouterView v-else />
  <TaskModal v-if="session.authenticated && openTaskId !== null" :task-id="openTaskId" @close="closeTask" />
  <AppDialog />
  <div v-if="toastMessage" id="toast" :class="toastKind" role="status">{{ toastMessage }}</div>
</template>
