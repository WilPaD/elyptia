<script setup lang="ts">
// Piezas de información de una tarea: fecha, prioridad, etiquetas y subtareas.
import { computed } from 'vue'
import { Calendar, Flag, ListTree } from '@lucide/vue'
import { colorFor, dueState, fmtDate, priorityInfo } from '@/lib/format'
import type { Task } from '@/lib/types'

const props = defineProps<{
  task: Task
  show: 'due' | 'priority' | 'tags' | 'subtasks'
}>()

const due = computed(() => dueState(props.task))
const prio = computed(() => priorityInfo(props.task.priority))
</script>

<template>
  <span v-if="show === 'due' && task.due_date" class="due" :class="due">
    <Calendar :size="13" />{{ fmtDate(task.due_date) }}
  </span>
  <span v-else-if="show === 'priority' && task.priority" class="prio" :style="{ '--c': prio.color }">
    <Flag :size="14" fill="currentColor" />{{ prio.label }}
  </span>
  <span v-else-if="show === 'tags' && task.tags.length" class="tags">
    <span v-for="tag in task.tags" :key="tag" class="tag" :style="{ '--c': colorFor(tag) }">{{ tag }}</span>
  </span>
  <span v-else-if="show === 'subtasks' && task.subtask_count" class="sub-badge">
    <ListTree :size="12" />{{ task.subtask_count }}
  </span>
</template>
