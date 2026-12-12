<script setup lang="ts">
// Lista de tareas que aparece al escribir @ en un doc.
import { computed, ref, watch } from 'vue'
import type { TaskRef } from '@/lib/types'

const props = defineProps<{
  items: TaskRef[]
  command: (attrs: { id: string; label: string }) => void
  rect: DOMRect | null
}>()

const selected = ref(0)
const style = computed(() =>
  props.rect ? { left: `${Math.max(8, Math.min(props.rect.left, window.innerWidth - 310))}px`, top: `${props.rect.bottom + 6}px` } : {},
)
watch(() => props.items, () => (selected.value = 0))

function choose(i: number) {
  const t = props.items[i]
  if (t) props.command({ id: String(t.id), label: t.title })
}

/** Lo llama la extensión de sugerencias con cada tecla. */
function onKeyDown(e: KeyboardEvent): boolean {
  const n = props.items.length
  if (!n) return false
  if (e.key === 'ArrowDown') selected.value = (selected.value + 1) % n
  else if (e.key === 'ArrowUp') selected.value = (selected.value + n - 1) % n
  else if (e.key === 'Enter' || e.key === 'Tab') choose(selected.value)
  else return false
  return true
}

defineExpose({ onKeyDown })
</script>

<template>
  <div
    v-if="rect"
    class="suggest"
    :style="style"
    @mousedown.prevent
  >
    <button
      v-for="(t, i) in items"
      :key="t.id"
      class="task-link"
      :class="{ selected: i === selected, done: t.is_done }"
      @mouseenter="selected = i"
      @click="choose(i)"
    >
      <span class="dot" :style="{ background: t.status_color }" />{{ t.title }}
      <span class="muted small" style="margin-left: auto">#{{ t.id }}</span>
    </button>
    <p v-if="!items.length" class="muted small pad">Ninguna tarea coincide.</p>
  </div>
</template>
