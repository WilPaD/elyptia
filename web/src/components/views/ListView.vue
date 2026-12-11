<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { Calendar, ChevronDown, Flag, Plus, Tag } from '@lucide/vue'
import QuickAdd from '@/components/ui/QuickAdd.vue'
import StatusDot from '@/components/ui/StatusDot.vue'
import StatusPill from '@/components/ui/StatusPill.vue'
import TaskMeta from '@/components/ui/TaskMeta.vue'
import { useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import type { List, Status, Task } from '@/lib/types'
import { usePrefs } from '@/stores/prefs'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ list: List }>()
const ws = useWorkspace()
const prefs = usePrefs()
const { openTask } = useTaskNav()

const collapsed = ref(new Set<number>())
const adders = ref<Record<number, InstanceType<typeof QuickAdd> | null>>({})

const groups = computed(() =>
  props.list.statuses
    .filter((s) => prefs.showClosed || !s.is_done)
    .map((status) => ({
      status,
      tasks: ws.tasks
        .filter((t) => t.status_id === status.id)
        .sort((a, b) => a.position - b.position || a.id - b.id),
    })),
)

function toggleGroup(id: number) {
  const next = new Set(collapsed.value)
  if (!next.delete(id)) next.add(id)
  collapsed.value = next
}

async function openAdder(status: Status) {
  if (collapsed.value.has(status.id)) toggleGroup(status.id)
  // espera a que el grupo se despliegue
  await nextTick()
  adders.value[status.id]?.open()
}

function create(status: Status, title: string) {
  void guard(() => ws.createTask({ list_id: props.list.id, title, status_id: status.id }))
}

function toggle(task: Task) {
  void guard(() => ws.toggleDone(task, props.list.statuses))
}
</script>

<template>
  <div class="listview">
    <div
      v-for="{ status, tasks } in groups"
      :key="status.id"
      class="group"
      :class="{ collapsed: collapsed.has(status.id) }"
    >
      <div class="group-head">
        <button class="caret" aria-label="Plegar" @click="toggleGroup(status.id)"><ChevronDown :size="14" /></button>
        <StatusPill :name="status.name" :color="status.color" />
        <span class="count">{{ tasks.length }}</span>
        <button class="icon-btn" title="Añadir tarea" @click="openAdder(status)"><Plus :size="14" /></button>
      </div>
      <div class="group-body">
        <div class="row head">
          <div>Nombre</div>
          <div>Fecha límite</div>
          <div>Prioridad</div>
          <div>Etiquetas</div>
        </div>
        <div
          v-for="task in tasks"
          :key="task.id"
          class="row task-row"
          :class="{ done: task.is_done }"
          @click="openTask(task.id)"
        >
          <div class="cell-name">
            <StatusDot :color="status.color" :done="task.is_done" @toggle="toggle(task)" />
            <span class="name">{{ task.title }}</span>
            <TaskMeta :task="task" show="subtasks" />
          </div>
          <div>
            <TaskMeta v-if="task.due_date" :task="task" show="due" />
            <span v-else class="empty-cell"><Calendar :size="14" /></span>
          </div>
          <div>
            <TaskMeta v-if="task.priority" :task="task" show="priority" />
            <span v-else class="empty-cell"><Flag :size="14" /></span>
          </div>
          <div>
            <TaskMeta v-if="task.tags.length" :task="task" show="tags" />
            <span v-else class="empty-cell"><Tag :size="14" /></span>
          </div>
        </div>
        <QuickAdd
          :ref="(el) => (adders[status.id] = el as InstanceType<typeof QuickAdd> | null)"
          @submit="create(status, $event)"
        />
      </div>
    </div>
  </div>
</template>
