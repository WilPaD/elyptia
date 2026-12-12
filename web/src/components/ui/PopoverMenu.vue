<script setup lang="ts">
// Menú desplegable anclado a su botón. Se cierra al hacer clic fuera o con Esc.
import { onBeforeUnmount, ref, watch } from 'vue'

const props = withDefaults(defineProps<{ align?: 'left' | 'right'; width?: string }>(), {
  align: 'left',
  width: '280px',
})
const open = defineModel<boolean>('open', { default: false })
const root = ref<HTMLElement | null>(null)

function onDocDown(e: MouseEvent) {
  if (root.value && !root.value.contains(e.target as Node)) open.value = false
}
function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    e.stopPropagation()
    open.value = false
  }
}

watch(open, (o) => {
  if (o) {
    // En el siguiente ciclo, para no cerrar con el mismo clic que lo abrió.
    setTimeout(() => document.addEventListener('mousedown', onDocDown), 0)
    document.addEventListener('keydown', onKey, true)
  } else {
    document.removeEventListener('mousedown', onDocDown)
    document.removeEventListener('keydown', onKey, true)
  }
})

onBeforeUnmount(() => {
  document.removeEventListener('mousedown', onDocDown)
  document.removeEventListener('keydown', onKey, true)
})

defineExpose({ close: () => (open.value = false) })
void props
</script>

<template>
  <div ref="root" class="popover-wrap">
    <slot name="trigger" :open="open" :toggle="() => (open = !open)" />
    <div v-if="open" class="popover" :class="align" :style="{ width }" role="dialog">
      <slot :close="() => (open = false)" />
    </div>
  </div>
</template>
