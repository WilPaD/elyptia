<script setup lang="ts">
import { Ban, Repeat } from '@lucide/vue'
import AssigneeStack from '@/components/ui/AssigneeStack.vue'
import TaskMeta from '@/components/ui/TaskMeta.vue'
import type { Task } from '@/lib/types'

defineProps<{ task: Task }>()
</script>

<template>
  <div class="card" :class="{ done: task.is_done }" :data-id="task.id" :data-task-id="task.id" :data-task-title="task.title" :data-task-list="task.list_id">
    <div v-if="task.parent_id" class="card-sub">Subtarea</div>
    <div class="card-title">
      <span v-if="task.blocked" class="blocked-badge" title="Bloqueada por otra tarea"><Ban :size="12" /></span>
      {{ task.title }}
    </div>
    <TaskMeta v-if="task.tags.length" :task="task" show="tags" />
    <div v-if="task.due_date || task.priority || task.subtask_count || task.assignees.length || task.recurrence" class="card-meta">
      <TaskMeta :task="task" show="due" />
      <TaskMeta :task="task" show="priority" />
      <TaskMeta :task="task" show="subtasks" />
      <span v-if="task.recurrence" class="sub-badge" title="Se repite"><Repeat :size="12" /></span>
      <span class="spacer" />
      <AssigneeStack v-if="task.assignees.length" :users="task.assignees" />
    </div>
  </div>
</template>
