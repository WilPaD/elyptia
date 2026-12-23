<script setup lang="ts">
// Diagrama de Gantt: una barra por tarea (inicio → vencimiento) y flechas de dependencia.
// Arrastrar la barra la mueve; arrastrar sus bordes cambia inicio o fin. Clic en la fila de una
// tarea sin fechas la programa ese día.
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useTaskNav, dragging } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import { api } from '@/lib/api'
import { localToday } from '@/lib/format'
import { barOf, dragDates, labelPlacement, visibleRange, type DragMode, type GanttLabelPlacement } from '@/lib/gantt'
import type { List, Task } from '@/lib/types'
import { addDays, daysBetween } from '@/lib/viewEngine'
import { useView } from '@/stores/view'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ list: List }>()
const ws = useWorkspace()
const view = useView()
const { openTask } = useTaskNav()

const today = localToday()
const zoom = ref<'day' | 'week'>('day')
const dayW = computed(() => (zoom.value === 'day' ? 34 : 14))
const ROW = 36
const scroller = ref<HTMLElement | null>(null)

// Tareas con fecha primero (por inicio), después las que no tienen.
const rows = computed(() => {
  const dated = view.tasks.filter((t) => barOf(t)).sort((a, b) => barOf(a)!.start.localeCompare(barOf(b)!.start) || a.id - b.id)
  const undated = view.tasks.filter((t) => !barOf(t))
  return [...dated, ...undated]
})

const range = computed(() => visibleRange(rows.value, today))
const days = computed(() => Array.from({ length: daysBetween(range.value.start, range.value.end) + 1 }, (_, i) => addDays(range.value.start, i)))
const width = computed(() => days.value.length * dayW.value)
const xOf = (day: string) => daysBetween(range.value.start, day) * dayW.value

const months = computed(() => {
  const out: { label: string; x: number; w: number }[] = []
  for (const d of days.value) {
    const key = d.slice(0, 7)
    const last = out[out.length - 1]
    if (last && last.label === key) last.w += dayW.value
    else out.push({ label: key, x: xOf(d), w: dayW.value })
  }
  return out.map((m) => {
    const [y = 0, mo = 1] = m.label.split('-').map(Number)
    const name = new Date(y, mo - 1, 1).toLocaleDateString('es', { month: 'long', year: 'numeric' })
    return { ...m, label: name.charAt(0).toUpperCase() + name.slice(1) }
  })
})

const isWeekend = (d: string) => {
  const [y = 0, m = 1, dd = 1] = d.split('-').map(Number)
  const w = new Date(y, m - 1, dd).getDay()
  return w === 0 || w === 6
}

// Dependencias de la lista
const deps = ref<{ task_id: number; depends_on: number }[]>([])
async function loadDeps() {
  deps.value = (await guard(() => api.listDependencies(props.list.id))) ?? []
}
watch(() => [props.list.id, ws.tasks], loadDeps, { immediate: true })

// ---------- Arrastre ----------
const drag = ref<{ task: Task; mode: DragMode; x0: number; delta: number; moved: boolean } | null>(null)

/** Barra que se dibuja (con la vista previa del arrastre). */
function barFor(t: Task) {
  const d = drag.value
  if (d && d.task.id === t.id && d.moved) {
    const nd = dragDates(t, d.mode, d.delta)
    return barOf(nd)
  }
  return barOf(t)
}

const rowIndex = computed(() => new Map(rows.value.map((t, i) => [t.id, i])))

function barPx(t: Task): number {
  const b = barFor(t)
  return b ? (daysBetween(b.start, b.end) + 1) * dayW.value : 0
}

function labelMode(t: Task): GanttLabelPlacement {
  const b = barFor(t)
  return b ? labelPlacement(barPx(t), xOf(b.start), width.value) : 'none'
}

const arrows = computed(() =>
  deps.value
    .map((d) => {
      const from = rows.value.find((t) => t.id === d.depends_on)
      const to = rows.value.find((t) => t.id === d.task_id)
      const fb = from && barFor(from)
      const tb = to && barFor(to)
      if (!from || !to || !fb || !tb) return null
      const x1 = xOf(fb.end) + dayW.value
      const y1 = rowIndex.value.get(from.id)! * ROW + ROW / 2
      const x2 = xOf(tb.start)
      const y2 = rowIndex.value.get(to.id)! * ROW + ROW / 2
      const mid = Math.max(x1 + 8, Math.min(x2 - 8, x1 + 16))
      const late = x2 < x1 // empieza antes de que termine la que la bloquea
      return { key: `${d.depends_on}-${d.task_id}`, d: `M${x1},${y1} H${mid} V${y2} H${x2 - 2}`, late }
    })
    .filter((a): a is NonNullable<typeof a> => a !== null),
)

function onDown(e: PointerEvent, task: Task, mode: DragMode) {
  if (e.button !== 0) return
  drag.value = { task, mode, x0: e.clientX, delta: 0, moved: false }
  document.addEventListener('pointermove', onMove)
  document.addEventListener('pointerup', onUp, { once: true })
}

function onMove(e: PointerEvent) {
  const d = drag.value
  if (!d) return
  const dx = e.clientX - d.x0
  if (!d.moved && Math.abs(dx) > 4) {
    d.moved = true
    dragging.value = true
  }
  d.delta = Math.round(dx / dayW.value)
}

async function onUp() {
  document.removeEventListener('pointermove', onMove)
  const d = drag.value
  drag.value = null
  dragging.value = false
  if (!d) return
  if (!d.moved) {
    openTask(d.task.id)
    return
  }
  if (d.delta === 0) return
  const next = dragDates(d.task, d.mode, d.delta)
  await guard(() => ws.updateTask(d.task.id, { start_date: next.start_date, due_date: next.due_date }))
}

/** Clic en la fila de una tarea sin fechas: se programa ese día. */
async function schedule(e: MouseEvent, task: Task) {
  if (barOf(task)) return
  const rect = (e.currentTarget as HTMLElement).getBoundingClientRect()
  const day = days.value[Math.floor((e.clientX - rect.left) / dayW.value)]
  if (day) await guard(() => ws.updateTask(task.id, { due_date: day }))
}

async function scrollToToday() {
  await nextTick()
  if (scroller.value) scroller.value.scrollLeft = Math.max(0, xOf(today) - 160)
}
onMounted(scrollToToday)
watch(zoom, scrollToToday)
onBeforeUnmount(() => document.removeEventListener('pointermove', onMove))
</script>

<template>
  <div class="gantt">
    <div class="gantt-head">
      <div class="tabs compact-tabs">
        <button :class="{ active: zoom === 'day' }" @click="zoom = 'day'">Días</button>
        <button :class="{ active: zoom === 'week' }" @click="zoom = 'week'">Semanas</button>
      </div>
      <button class="ghost small-btn" @click="scrollToToday">Hoy</button>
      <span class="hint">Arrastra una barra para moverla o sus bordes para cambiar inicio y fin. Haz clic en la fila de una tarea sin fechas para programarla.</span>
    </div>
    <div class="gantt-body">
      <div class="gantt-names">
        <div class="gantt-corner">Tarea</div>
        <button
          v-for="t in rows"
          :key="t.id"
          class="gantt-name"
          :class="{ done: t.is_done, undated: !barOf(t) }"
          :style="{ height: ROW + 'px' }"
          @click="openTask(t.id)"
        >
          <span class="dot" :style="{ background: t.status_color }" /><span class="gantt-name-text">{{ t.title }}</span>
        </button>
      </div>
      <div ref="scroller" class="gantt-scroll">
        <div class="gantt-timeline" :style="{ width: width + 'px' }">
          <div class="gantt-months">
            <span v-for="m in months" :key="m.x" :style="{ left: m.x + 'px', width: m.w + 'px' }"><b>{{ m.label }}</b></span>
          </div>
          <div class="gantt-days">
            <span
              v-for="d in days"
              :key="d"
              :class="{ weekend: isWeekend(d), today: d === today }"
              :style="{ width: dayW + 'px' }"
            >{{ zoom === 'day' || d.endsWith('-01') || Number(d.slice(8)) % 7 === 1 ? Number(d.slice(8)) : '' }}</span>
          </div>
          <div class="gantt-grid" :style="{ height: rows.length * ROW + 'px' }">
            <template v-if="zoom === 'day'">
              <span v-for="d in days" v-show="isWeekend(d)" :key="d" class="gantt-weekend" :style="{ left: xOf(d) + 'px', width: dayW + 'px' }" />
            </template>
            <span class="gantt-today" :style="{ left: xOf(today) + dayW / 2 + 'px' }" />
            <div
              v-for="(t, i) in rows"
              :key="t.id"
              class="gantt-row"
              :class="{ clickable: !barOf(t) }"
              :style="{ top: i * ROW + 'px', height: ROW + 'px' }"
              :title="barOf(t) ? '' : 'Haz clic en un día para programarla'"
              @click="schedule($event, t)"
            >
              <div
                v-if="barFor(t)"
                class="gantt-bar"
                :class="{ done: t.is_done, blocked: t.blocked, dragging: drag?.task.id === t.id && drag.moved }"
                :style="{
                  left: xOf(barFor(t)!.start) + 'px',
                  width: (daysBetween(barFor(t)!.start, barFor(t)!.end) + 1) * dayW + 'px',
                  '--c': t.status_color,
                }"
                :title="`${t.title}: ${barFor(t)!.start} → ${barFor(t)!.end}`"
                :data-task-id="t.id"
                :data-task-title="t.title"
                :data-task-list="t.list_id"
                @pointerdown.stop.prevent="onDown($event, t, 'move')"
                @click.stop
              >
                <span class="gantt-handle left" @pointerdown.stop.prevent="onDown($event, t, 'start')" />
                <span v-if="labelMode(t) === 'inside'" class="gantt-label">{{ t.title }}</span>
                <span class="gantt-handle right" @pointerdown.stop.prevent="onDown($event, t, 'end')" />
              </div>
              <span
                v-if="barFor(t) && (labelMode(t) === 'right' || labelMode(t) === 'left')"
                class="gantt-label outside"
                :class="[labelMode(t), { done: t.is_done }]"
                :style="{
                  left:
                    labelMode(t) === 'right'
                      ? xOf(barFor(t)!.start) + barPx(t) + 6 + 'px'
                      : xOf(barFor(t)!.start) - 6 + 'px',
                }"
                aria-hidden="true"
              >{{ t.title }}</span>
            </div>
            <svg class="gantt-arrows" :width="width" :height="rows.length * ROW">
              <defs>
                <marker id="gantt-arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto">
                  <path d="M0,0 L10,5 L0,10 z" fill="var(--muted)" />
                </marker>
                <marker id="gantt-arrow-late" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto">
                  <path d="M0,0 L10,5 L0,10 z" fill="var(--danger)" />
                </marker>
              </defs>
              <path
                v-for="a in arrows"
                :key="a.key"
                :d="a.d"
                fill="none"
                :stroke="a.late ? 'var(--danger)' : 'var(--muted)'"
                stroke-width="1.5"
                :marker-end="a.late ? 'url(#gantt-arrow-late)' : 'url(#gantt-arrow)'"
              />
            </svg>
          </div>
        </div>
      </div>
    </div>
    <p v-if="!rows.length" class="muted small pad">No hay tareas que coincidan con la vista.</p>
  </div>
</template>
