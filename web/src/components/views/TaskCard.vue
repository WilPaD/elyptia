<script setup lang="ts">
import { computed } from 'vue'
import { Ban, Flag, Repeat } from '@lucide/vue'
import AssigneePicker from '@/components/ui/AssigneePicker.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import TaskMeta from '@/components/ui/TaskMeta.vue'
import type { SelectOption } from '@/components/ui/select'
import { PRIORITIES } from '@/lib/format'
import type { Member, Priority, Status, Task, TaskPatch } from '@/lib/types'

const props = defineProps<{ task: Task; statuses: Status[]; members: Member[] }>()
const emit = defineEmits<{ change: [patch: TaskPatch] }>()

const statusOptions = computed<SelectOption[]>(() =>
  props.statuses.map((s) => ({ value: s.id, label: s.name, color: s.color })),
)
const priorityOptions: SelectOption[] = PRIORITIES.map((p) => ({
  value: p.value,
  label: p.label,
  ...(p.value ? { icon: Flag, color: p.color } : { triggerLabel: 'Prioridad' }),
}))
</script>

<template>
  <div class="card" :class="{ done: task.is_done }" :data-id="task.id" :data-task-id="task.id" :data-task-title="task.title" :data-task-list="task.list_id">
    <div v-if="task.parent_id" class="card-sub">Subtarea</div>
    <div class="card-title">
      <span v-if="task.blocked" class="blocked-badge" title="Bloqueada por otra tarea"><Ban :size="12" /></span>
      {{ task.title }}
    </div>
    <TaskMeta v-if="task.tags.length" :task="task" show="tags" />
    <div v-if="task.due_date || task.subtask_count || task.recurrence" class="card-meta">
      <TaskMeta :task="task" show="due" />
      <TaskMeta :task="task" show="subtasks" />
      <span v-if="task.recurrence" class="sub-badge" title="Se repite"><Repeat :size="12" /></span>
    </div>
    <div class="card-quick" @click.stop @pointerdown.stop @mousedown.stop @touchstart.stop>
      <SelectMenu
        class="card-status-select"
        :model-value="task.status_id"
        :options="statusOptions"
        label="Estado"
        variant="status"
        :menu-width="210"
        @update:model-value="emit('change', { status_id: Number($event) })"
      />
      <SelectMenu
        class="card-priority-select"
        :model-value="task.priority"
        :options="priorityOptions"
        label="Prioridad"
        variant="inline"
        placeholder="Prioridad"
        :menu-width="200"
        @update:model-value="emit('change', { priority: Number($event) as Priority })"
      />
      <span class="spacer" />
      <AssigneePicker
        :users="task.assignees"
        :members="members"
        compact
        @change="emit('change', { assignees: $event })"
      />
    </div>
  </div>
</template>
