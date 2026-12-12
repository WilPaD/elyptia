<script setup lang="ts">
// Barras horizontales con etiqueta y valor.
import { computed } from 'vue'

const props = withDefaults(
  defineProps<{ items: { label: string; value: number; color?: string | null }[]; format?: (v: number) => string }>(),
  { format: (v: number) => String(v) },
)
const max = computed(() => Math.max(1, ...props.items.map((i) => i.value)))
</script>

<template>
  <div class="barlist">
    <div v-for="(it, i) in items" :key="i" class="barlist-row">
      <span class="barlist-label" :title="it.label">{{ it.label }}</span>
      <span class="barlist-track">
        <span class="barlist-bar" :style="{ width: `${(it.value / max) * 100}%`, background: it.color ?? 'var(--accent)' }" />
      </span>
      <span class="barlist-value">{{ format(it.value) }}</span>
    </div>
    <p v-if="!items.length" class="muted small">Sin datos todavía.</p>
  </div>
</template>
