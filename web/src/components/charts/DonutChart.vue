<script setup lang="ts">
// Gráfico de anillo con leyenda.
import { computed } from 'vue'

const props = defineProps<{ items: { label: string; value: number; color?: string | null }[] }>()
const FALLBACK = ['var(--accent)', 'var(--accent-warm)', 'var(--success)', 'var(--warning)', 'var(--danger)', 'var(--muted)']
const R = 42
const C = 2 * Math.PI * R

const total = computed(() => props.items.reduce((s, i) => s + i.value, 0))
const segments = computed(() => {
  let offset = 0
  return props.items
    .filter((i) => i.value > 0)
    .map((it, idx) => {
      const len = (it.value / Math.max(1, total.value)) * C
      const seg = { ...it, color: it.color ?? FALLBACK[idx % FALLBACK.length]!, dash: `${len} ${C - len}`, offset: -offset }
      offset += len
      return seg
    })
})
</script>

<template>
  <div class="donut">
    <svg viewBox="0 0 120 120" role="img" :aria-label="`Total ${total}`">
      <circle cx="60" cy="60" :r="R" fill="none" stroke="var(--hover)" stroke-width="16" />
      <circle
        v-for="(s, i) in segments"
        :key="i"
        cx="60"
        cy="60"
        :r="R"
        fill="none"
        :stroke="s.color"
        stroke-width="16"
        :stroke-dasharray="s.dash"
        :stroke-dashoffset="s.offset"
        transform="rotate(-90 60 60)"
      />
      <text x="60" y="58" text-anchor="middle" class="donut-total">{{ total }}</text>
      <text x="60" y="74" text-anchor="middle" class="donut-caption">tareas</text>
    </svg>
    <ul class="legend">
      <li v-for="(s, i) in segments" :key="i"><span class="dot" :style="{ background: s.color }" />{{ s.label }} <strong>{{ s.value }}</strong></li>
    </ul>
  </div>
</template>
