<script setup lang="ts">
import { computed, ref, watchEffect } from 'vue'
import { VueDraggable, type SortableEvent } from 'vue-draggable-plus'
import { Pencil, Plus, Trash2 } from '@lucide/vue'
import QuickAdd from '@/components/ui/QuickAdd.vue'
import StatusPill from '@/components/ui/StatusPill.vue'
import TaskCard from './TaskCard.vue'
import { ask, confirmDelete } from '@/composables/dialog'
import { dragging, useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import { positionBetween } from '@/lib/format'
import type { List, Status, Task, TaskPatch } from '@/lib/types'
import { useView } from '@/stores/view'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ list: List }>()
const ws = useWorkspace()
const view = useView()
const { openTask } = useTaskNav()

const statuses = computed(() => props.list.statuses.filter((s) => view.config.showClosed || !s.is_done))

// Una copia editable por columna: SortableJS la reordena al arrastrar.
const columns = ref<Record<number, Task[]>>({})
watchEffect(() => {
  const next: Record<number, Task[]> = {}
  for (const s of props.list.statuses) {
    // view.tasks ya viene filtrada y ordenada según la vista.
    next[s.id] = view.tasks.filter((t) => t.status_id === s.id)
  }
  columns.value = next
})

function onEnd(evt: SortableEvent) {
  dragging.value = false
  const id = Number(evt.item.dataset.id)
  const to = Number((evt.to as HTMLElement).dataset.status)
  const from = Number((evt.from as HTMLElement).dataset.status)
  if (from === to && evt.oldIndex === evt.newIndex) return
  const column = columns.value[to] ?? []
  const index = column.findIndex((t) => t.id === id)
  if (index < 0) return
  const position = positionBetween(column[index - 1]?.position, column[index + 1]?.position)
  void guard(() => ws.moveTask(id, to, position))
}

function create(status: Status, title: string) {
  void guard(() => ws.createTask({ list_id: props.list.id, title, status_id: status.id }))
}

function save(task: Task, patch: TaskPatch) {
  void guard(() => ws.updateTask(task.id, patch))
}

async function addStatus() {
  const name = await ask('Nuevo estado')
  if (name) await guard(() => ws.createStatus(name))
}

async function renameStatus(s: Status) {
  const name = await ask('Renombrar estado', s.name)
  if (name) await guard(() => ws.renameStatus(s.id, name))
}

async function removeStatus(s: Status) {
  if (await confirmDelete(`¿Eliminar el estado «${s.name}»?`, 'Sus tareas pasarán al primer estado restante.')) {
    await guard(() => ws.deleteStatus(s.id))
  }
}
</script>

<template>
  <div class="board">
    <div v-for="s in statuses" :key="s.id" class="column" :style="{ '--c': s.color }">
      <div class="col-head">
        <StatusPill :name="s.name" :color="s.color" />
        <span class="count">{{ columns[s.id]?.length ?? 0 }}</span>
        <span class="row-actions">
          <button class="icon-btn" title="Renombrar estado" @click="renameStatus(s)"><Pencil :size="13" /></button>
          <button class="icon-btn danger" title="Eliminar estado" @click="removeStatus(s)">
            <Trash2 :size="13" />
          </button>
        </span>
      </div>
      <VueDraggable
        v-if="columns[s.id]"
        v-model="columns[s.id]!"
        class="col-body"
        :data-status="s.id"
        group="tasks"
        :animation="150"
        :force-fallback="true"
        ghost-class="card-ghost"
        drag-class="card-drag"
        @start="dragging = true"
        @end="onEnd"
      >
        <TaskCard
          v-for="t in columns[s.id]"
          :key="t.id"
          :task="t"
          :statuses="list.statuses"
          :members="view.ctx.members"
          @click="openTask(t.id)"
          @change="save(t, $event)"
        />
      </VueDraggable>
      <QuickAdd @submit="create(s, $event)" />
    </div>
    <button class="add-column" @click="addStatus"><Plus :size="14" />Añadir estado</button>
  </div>
</template>
