<script setup lang="ts">
// Calendario mensual o semanal. Arrastrar una tarea a otro día cambia su fecha límite
// (y desplaza la de inicio lo mismo). El arrastre usa eventos de puntero, así que
// funciona igual con ratón, en pantallas táctiles y en la app de escritorio.
import { computed, onBeforeUnmount, ref } from 'vue'
import { ChevronLeft, ChevronRight, Plus } from '@lucide/vue'
import { ask } from '@/composables/dialog'
import { dragging, useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import { localToday } from '@/lib/format'
import type { List, Task } from '@/lib/types'
import { addDays, daysBetween } from '@/lib/viewEngine'
import { useView } from '@/stores/view'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ list: List }>()
const ws = useWorkspace()
const view = useView()
const { openTask } = useTaskNav()

const today = localToday()
const month = ref(today.slice(0, 7) + '-01')
/** Lunes de la semana de una fecha. */
const mondayOf = (d: string) => {
  const [y = 0, m = 1, day = 1] = d.split('-').map(Number)
  return addDays(d, -((new Date(y, m - 1, day).getDay() + 6) % 7))
}
const MODE_KEY = 'elyptia-calendario'
const mode = ref<'month' | 'week'>(localStorage.getItem(MODE_KEY) === 'week' ? 'week' : 'month')
const week = ref(mondayOf(today))
function setMode(m: 'month' | 'week') {
  mode.value = m
  localStorage.setItem(MODE_KEY, m)
  // Se pasa al mismo periodo: la semana de hoy si está en el mes que se veía, o su primera.
  if (m === 'week') week.value = today.startsWith(month.value.slice(0, 7)) ? mondayOf(today) : mondayOf(month.value)
  else month.value = addDays(week.value, 3).slice(0, 7) + '-01'
}
const WEEKDAYS = ['lun', 'mar', 'mié', 'jue', 'vie', 'sáb', 'dom']
/** Duración máxima que se dibuja como franja (días). */
const MAX_SPAN = 62

const asDate = (d: string) => {
  const [y = 0, m = 1, day = 1] = d.split('-').map(Number)
  return new Date(y, m - 1, day)
}

const monthLabel = computed(() => {
  if (mode.value === 'week') {
    const [a, b] = [asDate(week.value), asDate(addDays(week.value, 6))]
    const sameMonth = a.getMonth() === b.getMonth()
    const left = a.toLocaleDateString('es', sameMonth ? { day: 'numeric' } : { day: 'numeric', month: 'short' })
    return `${left} – ${b.toLocaleDateString('es', { day: 'numeric', month: 'short', year: 'numeric' })}`
  }
  const s = asDate(month.value).toLocaleDateString('es', { month: 'long', year: 'numeric' })
  return s.charAt(0).toUpperCase() + s.slice(1)
})

/** Mes: 6 semanas empezando en lunes. Semana: sus 7 días. */
const days = computed(() => {
  if (mode.value === 'week') return Array.from({ length: 7 }, (_, i) => addDays(week.value, i))
  const start = mondayOf(month.value)
  return Array.from({ length: 42 }, (_, i) => addDays(start, i))
})

const range = computed(() => ({ from: days.value[0]!, to: days.value[days.value.length - 1]! }))

/** Tareas por día: el día límite, o todos los días entre inicio y límite. */
const byDay = computed(() => {
  const map = new Map<string, { task: Task; first: boolean; span: boolean }[]>()
  for (const t of view.tasks) {
    if (!t.due_date) continue
    const start = t.start_date && daysBetween(t.start_date, t.due_date) <= MAX_SPAN ? t.start_date : t.due_date
    if (t.due_date < range.value.from || start > range.value.to) continue
    let d = start < range.value.from ? range.value.from : start
    while (d <= t.due_date && d <= range.value.to) {
      const isMonday = days.value.indexOf(d) % 7 === 0
      const entry = { task: t, first: d === start || isMonday, span: start !== t.due_date }
      if (!map.has(d)) map.set(d, [])
      map.get(d)!.push(entry)
      d = addDays(d, 1)
    }
  }
  return map
})

const unscheduled = computed(() => view.tasks.filter((t) => !t.due_date && !t.is_done))

function shift(n: number) {
  if (mode.value === 'week') {
    week.value = addDays(week.value, 7 * n)
    return
  }
  const [y = 0, m = 1] = month.value.split('-').map(Number)
  const d = new Date(y, m - 1 + n, 1)
  month.value = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-01`
}

async function createOn(day: string) {
  const title = await ask(`Nueva tarea para el ${Number(day.slice(8))}`)
  if (title) await guard(() => ws.createTask({ list_id: props.list.id, title, due_date: day }))
}

// ---------- Arrastrar ----------

const drag = ref<{ task: Task; x: number; y: number; moved: boolean; from: string | null } | null>(null)
const hoverDay = ref<string | null>(null)

function onPointerDown(e: PointerEvent, task: Task, from: string | null) {
  if (e.button !== 0) return
  drag.value = { task, x: e.clientX, y: e.clientY, moved: false, from }
  document.addEventListener('pointermove', onPointerMove)
  document.addEventListener('pointerup', onPointerUp, { once: true })
}

function dayAt(x: number, y: number): string | null {
  const el = document.elementFromPoint(x, y)?.closest<HTMLElement>('[data-day]')
  return el?.dataset.day ?? null
}

function onPointerMove(e: PointerEvent) {
  const d = drag.value
  if (!d) return
  if (!d.moved && Math.hypot(e.clientX - d.x, e.clientY - d.y) > 5) {
    d.moved = true
    dragging.value = true
  }
  if (d.moved) {
    d.x = e.clientX
    d.y = e.clientY
    hoverDay.value = dayAt(e.clientX, e.clientY)
  }
}

async function onPointerUp(e: PointerEvent) {
  document.removeEventListener('pointermove', onPointerMove)
  const d = drag.value
  drag.value = null
  hoverDay.value = null
  dragging.value = false
  if (!d) return
  if (!d.moved) {
    openTask(d.task.id)
    return
  }
  const target = dayAt(e.clientX, e.clientY)
  if (!target) return
  const t = d.task
  if (t.due_date) {
    // Mueve el intervalo completo según el día desde el que se arrastró.
    const delta = daysBetween(d.from ?? t.due_date, target)
    if (delta === 0) return
    await guard(() =>
      ws.updateTask(t.id, {
        due_date: addDays(t.due_date!, delta),
        start_date: t.start_date ? addDays(t.start_date, delta) : undefined,
      }),
    )
  } else {
    await guard(() => ws.updateTask(t.id, { due_date: target }))
  }
}

onBeforeUnmount(() => document.removeEventListener('pointermove', onPointerMove))
</script>

<template>
  <div class="calendar">
    <div class="cal-main">
      <div class="cal-head">
        <button class="icon-btn" :title="mode === 'week' ? 'Semana anterior' : 'Mes anterior'" @click="shift(-1)"><ChevronLeft :size="16" /></button>
        <button class="icon-btn" :title="mode === 'week' ? 'Semana siguiente' : 'Mes siguiente'" @click="shift(1)"><ChevronRight :size="16" /></button>
        <h2>{{ monthLabel }}</h2>
        <button class="ghost small-btn" @click="month = today.slice(0, 7) + '-01'; week = mondayOf(today)">Hoy</button>
        <div class="cal-mode" role="group" aria-label="Periodo">
          <button class="small-btn" :class="{ on: mode === 'month' }" :aria-pressed="mode === 'month'" @click="setMode('month')">Mes</button>
          <button class="small-btn" :class="{ on: mode === 'week' }" :aria-pressed="mode === 'week'" @click="setMode('week')">Semana</button>
        </div>
      </div>
      <div class="cal-grid" :class="{ week: mode === 'week' }">
        <div v-for="(w, i) in WEEKDAYS" :key="w" class="cal-weekday">
          {{ mode === 'week' ? `${w} ${Number(days[i]!.slice(8))}` : w }}
        </div>
        <div
          v-for="day in days"
          :key="day"
          class="cal-day"
          :class="{
            other: mode === 'month' && day.slice(0, 7) !== month.slice(0, 7),
            today: day === today,
            hover: hoverDay === day,
          }"
          :data-day="day"
        >
          <div class="cal-day-head">
            <span class="cal-num">{{ mode === 'week' ? '' : Number(day.slice(8)) }}</span>
            <button class="icon-btn cal-add" title="Nueva tarea este día" @click="createOn(day)"><Plus :size="12" /></button>
          </div>
          <div class="cal-items">
            <div
              v-for="item in byDay.get(day) ?? []"
              :key="item.task.id"
              class="cal-chip"
              :class="{ done: item.task.is_done, cont: !item.first, span: item.span, dragged: drag?.moved && drag.task.id === item.task.id }"
              :style="{ '--c': item.task.status_color }"
              :title="item.task.title"
              :data-task-id="item.task.id"
              :data-task-title="item.task.title"
              :data-task-list="item.task.list_id"
              @pointerdown.prevent="onPointerDown($event, item.task, day)"
            >
              {{ item.first || mode === 'week' ? item.task.title : '' }}
            </div>
          </div>
        </div>
      </div>
    </div>

    <aside class="cal-side">
      <div class="cal-side-head">Sin fecha <span class="count">{{ unscheduled.length }}</span></div>
      <p class="hint">Arrástralas a un día para programarlas.</p>
      <div
        v-for="t in unscheduled"
        :key="t.id"
        class="cal-chip loose"
        :style="{ '--c': t.status_color }"
        :data-task-id="t.id"
        :data-task-title="t.title"
        :data-task-list="t.list_id"
        @pointerdown.prevent="onPointerDown($event, t, null)"
      >
        {{ t.title }}
      </div>
    </aside>

    <div v-if="drag?.moved" class="cal-ghost" :style="{ left: drag.x + 8 + 'px', top: drag.y + 8 + 'px', '--c': drag.task.status_color }">
      {{ drag.task.title }}
    </div>
  </div>
</template>
