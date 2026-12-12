<script setup lang="ts">
// Gráfico de líneas (o columnas) con varias series. Valores `null` = sin dato (no se dibujan).
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'

interface Series {
  name: string
  color: string
  values: (number | null)[]
  dashed?: boolean
  /** Dibujar como columnas en lugar de línea. */
  bars?: boolean
}

const props = defineProps<{ labels: string[]; series: Series[]; height?: number }>()
// Se dibuja al ancho real del contenedor: así el texto conserva su tamaño.
const box = ref<HTMLElement | null>(null)
const W = ref(520)
let observer: ResizeObserver | undefined
onMounted(() => {
  if (!box.value) return
  W.value = Math.max(200, box.value.clientWidth)
  observer = new ResizeObserver(([e]) => {
    if (e) W.value = Math.max(200, Math.round(e.contentRect.width))
  })
  observer.observe(box.value)
})
onBeforeUnmount(() => observer?.disconnect())
const H = computed(() => props.height ?? 200)
const PAD = { top: 12, right: 12, bottom: 26, left: 34 }

const max = computed(() => {
  const all = props.series.flatMap((s) => s.values.filter((v): v is number => v !== null))
  const m = Math.max(1, ...all)
  // Redondeo agradable para el eje
  const step = 10 ** Math.floor(Math.log10(m))
  return Math.ceil(m / step) * step
})
const n = computed(() => Math.max(1, props.labels.length))
const x = (i: number) => PAD.left + ((W.value - PAD.left - PAD.right) * (n.value === 1 ? 0.5 : i / (n.value - 1)))
const colX = (i: number) => PAD.left + ((W.value - PAD.left - PAD.right) * (i + 0.5)) / n.value
const y = (v: number) => PAD.top + (H.value - PAD.top - PAD.bottom) * (1 - v / max.value)

function path(values: (number | null)[]): string {
  let d = ''
  let pen = false
  values.forEach((v, i) => {
    if (v === null) {
      pen = false
      return
    }
    d += `${pen ? 'L' : 'M'}${x(i).toFixed(1)},${y(v).toFixed(1)} `
    pen = true
  })
  return d
}

const ticks = computed(() => [0, 0.5, 1].map((f) => Math.round(max.value * f)))
/** Mostrar como mucho ~8 etiquetas en el eje X. */
const labelEvery = computed(() => Math.ceil(n.value / Math.max(2, Math.floor(W.value / 70))))
const barWidth = computed(() => Math.max(4, ((W.value - PAD.left - PAD.right) / n.value) * 0.6 / Math.max(1, props.series.filter((s) => s.bars).length)))
</script>

<template>
  <div ref="box" class="linechart">
    <svg :viewBox="`0 0 ${W} ${H}`" :width="W" :height="H" role="img">
      <g class="axis">
        <template v-for="t in ticks" :key="t">
          <line :x1="PAD.left" :x2="W - PAD.right" :y1="y(t)" :y2="y(t)" />
          <text :x="PAD.left - 6" :y="y(t) + 4" text-anchor="end">{{ t }}</text>
        </template>
        <template v-for="(l, i) in labels" :key="i">
          <text v-if="i % labelEvery === 0" :x="series.some((s) => s.bars) ? colX(i) : x(i)" :y="H - 8" text-anchor="middle">{{ l }}</text>
        </template>
      </g>
      <template v-for="s in series" :key="s.name">
        <template v-if="s.bars">
          <rect
            v-for="(v, i) in s.values"
            :key="i"
            :x="colX(i) - barWidth / 2"
            :y="v === null ? 0 : y(v)"
            :width="barWidth"
            :height="v === null ? 0 : y(0) - y(v)"
            :fill="s.color"
            rx="3"
          />
        </template>
        <path v-else :d="path(s.values)" fill="none" :stroke="s.color" stroke-width="2.5" :stroke-dasharray="s.dashed ? '5 5' : undefined" stroke-linejoin="round" />
      </template>
    </svg>
    <ul class="legend horizontal">
      <li v-for="s in series" :key="s.name"><span class="dot" :style="{ background: s.color }" />{{ s.name }}</li>
    </ul>
  </div>
</template>
