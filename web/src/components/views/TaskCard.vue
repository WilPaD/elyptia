<script setup lang="ts">
import TaskMeta from '@/components/ui/TaskMeta.vue'
import type { Task } from '@/lib/types'

defineProps<{ task: Task }>()
</script>

<template>
  <div class="card" :class="{ done: task.is_done }" :data-id="task.id">
    <div v-if="task.parent_id" class="card-sub">Subtarea</div>
    <div class="card-title">{{ task.title }}</div>
    <TaskMeta v-if="task.tags.length" :task="task" show="tags" />
    <div v-if="task.due_date || task.priority || task.subtask_count" class="card-meta">
      <TaskMeta :task="task" show="due" />
      <TaskMeta :task="task" show="priority" />
      <TaskMeta :task="task" show="subtasks" />
    </div>
  </div>
</template>
