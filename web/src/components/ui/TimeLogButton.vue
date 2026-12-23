<script setup lang="ts">
// Control de tiempo: muestra el total y abre el diálogo para registrar tiempo.
import { Plus } from '@lucide/vue'
import { fmtDuration } from '@/lib/format'

withDefaults(defineProps<{ seconds?: number | null; compact?: boolean }>(), { compact: false })
const emit = defineEmits<{ log: [] }>()
</script>

<template>
  <button
    type="button"
    class="time-cell"
    :class="{ compact, empty: !seconds }"
    :title="seconds ? 'Registrar más tiempo' : 'Registrar tiempo'"
    :aria-label="seconds ? `Tiempo registrado: ${fmtDuration(seconds)}. Registrar más tiempo` : 'Registrar tiempo'"
    @click.stop="emit('log')"
  >
    <span class="time-total" :class="{ empty: !seconds }">{{ seconds ? fmtDuration(seconds) : compact ? '—' : 'Sin tiempo' }}</span>
    <span class="time-log-action"><Plus :size="12" /><span v-if="!compact">Registrar</span></span>
  </button>
</template>
