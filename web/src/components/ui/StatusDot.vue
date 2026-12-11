<script setup lang="ts">
import { Check } from '@lucide/vue'

defineProps<{ color: string; done: boolean }>()
defineEmits<{ toggle: [] }>()
</script>

<template>
  <button
    type="button"
    class="status-dot"
    :class="{ on: done }"
    :style="{ '--c': color }"
    :title="done ? 'Reabrir' : 'Completar'"
    :aria-label="done ? 'Reabrir' : 'Completar'"
    @click.stop="$emit('toggle')"
  >
    <Check :size="10" :stroke-width="3" />
  </button>
</template>
