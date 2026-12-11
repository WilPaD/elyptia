<script setup lang="ts">
import { onMounted } from 'vue'
import AppSidebar from '@/components/AppSidebar.vue'
import TaskModal from '@/components/task/TaskModal.vue'
import AppDialog from '@/components/ui/AppDialog.vue'
import { dialogState } from '@/composables/dialog'
import { dragging, useTaskNav } from '@/composables/navigation'
import { guard, toastMessage } from '@/composables/toast'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const { openTaskId, closeTask } = useTaskNav()

/** No recargar mientras el usuario escribe, arrastra o tiene un diálogo abierto. */
function isBusy(): boolean {
  if (dialogState.open || dragging.value) return true
  const a = document.activeElement
  return !!a && a.id !== 'search' && a.matches('input, textarea, select')
}

onMounted(async () => {
  await guard(() => ws.loadTree())
  ws.startSync(isBusy)
})
</script>

<template>
  <div class="shell">
    <AppSidebar />
    <main id="main">
      <RouterView />
    </main>
  </div>
  <TaskModal v-if="openTaskId !== null" :task-id="openTaskId" @close="closeTask" />
  <AppDialog />
  <div v-if="toastMessage" id="toast" role="status">{{ toastMessage }}</div>
</template>
