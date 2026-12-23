<script setup lang="ts">
// Calendario mensual o semanal. Cada tarea se muestra en su fecha límite (con un indicador si
// tiene rango de inicio) para que la agenda sea clara; el panel lateral muestra el día elegido.
// Arrastrar una tarea a otro día cambia su fecha límite (y desplaza la de inicio lo mismo).
import { computed, onBeforeUnmount, ref } from 'vue'
import { CalendarRange, ChevronLeft, ChevronRight, Plus } from '@lucide/vue'
import StatusPill from '@/components/ui/StatusPill.vue'
import TaskQuickEdit from '@/components/ui/TaskQuickEdit.vue'
import { ask } from '@/composables/dialog'
import { dragging, useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import { fmtDate, localToday, priorityInfo } from '@/lib/format'
import type { List, Task, TaskPatch } from '@/lib/types'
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
const selectedDay = ref(today)

const WEEKDAYS = ['lun', 'mar', 'mié', 'jue', 'vie', 'sáb', 'dom']

const asDate = (d: string) => {
  const [y = 0, m = 1, day = 1] = d.split('-').map(Number)
  return new Date(y, m - 1, day)
}

const dayNum = (d: string) => Number(d.slice(8))
const dayAria = (d: string) => asDate(d).toLocaleDateString('es-ES', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' })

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

const selectedLabel = computed(() => {
  const d = asDate(selectedDay.value)
  const text = d.toLocaleDateString('es-ES', { weekday: 'long', day: 'numeric', month: 'long' })
  const label = text.charAt(0).toUpperCase() + text.slice(1)
  return selectedDay.value === today ? `Hoy · ${label}` : label
})

function setMode(m: 'month' | 'week') {
  mode.value = m
  localStorage.setItem(MODE_KEY, m)
  if (m === 'week') {
    week.value = today.startsWith(month.value.slice(0, 7)) ? mondayOf(today) : mondayOf(month.value)
    selectedDay.value = today >= week.value && today <= addDays(week.value, 6) ? today : week.value
  } else {
    month.value = addDays(week.value, 3).slice(0, 7) + '-01'
    selectedDay.value = today.startsWith(month.value.slice(0, 7)) ? today : month.value
  }
}

/** Mes: 6 semanas empezando en lunes. Semana: sus 7 días. */
const days = computed(() => {
  if (mode.value === 'week') return Array.from({ length: 7 }, (_, i) => addDays(week.value, i))
  const [y = 0, m = 1] = month.value.split('-').map(Number)
  const offset = (new Date(y, m - 1, 1).getDay() + 6) % 7
  const daysInMonth = new Date(y, m, 0).getDate()
  const total = Math.ceil((offset + daysInMonth) / 7) * 7
  const start = addDays(month.value, -offset)
  return Array.from({ length: total }, (_, i) => addDays(start, i))
})
const weeks = computed(() => {
  const out: string[][] = []
  for (let i = 0; i < days.value.length; i += 7) out.push(days.value.slice(i, i + 7))
  return out
})
const range = computed(() => ({ from: days.value[0]!, to: days.value[days.value.length - 1]! }))

/** Tareas del día en su fecha límite, ordenadas: primero pendientes y con más prioridad. */
const tasksByDay = computed(() => {
  const map = new Map<string, Task[]>()
  for (const t of view.tasks) {
    const due = t.due_date
    if (!due || due < range.value.from || due > range.value.to) continue
    if (!map.has(due)) map.set(due, [])
    map.get(due)!.push(t)
  }
  const rank = (t: Task) => (t.is_done ? 100 : 0) + (t.priority || 5)
  for (const [day, list] of map) {
    map.set(
      day,
      list.slice().sort((a, b) => rank(a) - rank(b) || a.position - b.position || a.id - b.id),
    )
  }
  return map
})

const limit = computed(() => (mode.value === 'month' ? 2 : 12))
function visible(day: string): Task[] {
  return (tasksByDay.value.get(day) ?? []).slice(0, limit.value)
}
function extra(day: string): number {
  return Math.max(0, (tasksByDay.value.get(day)?.length ?? 0) - limit.value)
}
const selectedTasks = computed(() => tasksByDay.value.get(selectedDay.value) ?? [])

function rangeText(t: Task): string {
  const start = t.start_date
  const due = t.due_date
  if (!start || !due || start === due) return ''
  return `${fmtDate(start)} – ${fmtDate(due)}`
}
function taskTooltip(t: Task): string {
  const parts = [t.title, t.status_name]
  if (t.priority) parts.push(priorityInfo(t.priority).label)
  if (rangeText(t)) parts.push(rangeText(t))
  return parts.join(' · ')
}

const unscheduled = computed(() => view.tasks.filter((t) => !t.due_date && !t.is_done))

function selectDay(day: string) {
  selectedDay.value = day
}

function goToday() {
  month.value = today.slice(0, 7) + '-01'
  week.value = mondayOf(today)
  selectedDay.value = today
}

function shift(n: number) {
  if (mode.value === 'week') {
    week.value = addDays(week.value, 7 * n)
    selectedDay.value = today >= week.value && today <= addDays(week.value, 6) ? today : week.value
    return
  }
  const [y = 0, m = 1] = month.value.split('-').map(Number)
  const d = new Date(y, m - 1 + n, 1)
  month.value = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-01`
  selectedDay.value = today.startsWith(month.value.slice(0, 7)) ? today : month.value
}

async function createOn(day: string) {
  const title = await ask(`Nueva tarea para el ${dayNum(day)}`)
  if (title) {
    selectDay(day)
    await guard(() => ws.createTask({ list_id: props.list.id, title, due_date: day }))
  }
}

function save(task: Task, patch: TaskPatch) {
  void guard(() => ws.updateTask(task.id, patch))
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
  selectDay(target)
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
        <button class="icon-btn cal-nav" :title="mode === 'week' ? 'Semana anterior' : 'Mes anterior'" @click="shift(-1)">
          <ChevronLeft :size="17" />
        </button>
        <button class="icon-btn cal-nav" :title="mode === 'week' ? 'Semana siguiente' : 'Mes siguiente'" @click="shift(1)">
          <ChevronRight :size="17" />
        </button>
        <div class="cal-title">
          <h2>{{ monthLabel }}</h2>
          <p class="cal-subtitle">Tareas por fecha límite · arrastra una tarea para reprogramarla</p>
        </div>
        <button class="ghost small-btn" @click="goToday">Hoy</button>
        <div class="cal-mode" role="group" aria-label="Periodo">
          <button class="small-btn" :class="{ on: mode === 'month' }" :aria-pressed="mode === 'month'" @click="setMode('month')">Mes</button>
          <button class="small-btn" :class="{ on: mode === 'week' }" :aria-pressed="mode === 'week'" @click="setMode('week')">Semana</button>
        </div>
      </div>

      <div class="cal-grid" :class="{ week: mode === 'week' }" role="grid" :aria-label="`Calendario: ${monthLabel}`">
        <div class="cal-weekday-row" role="row">
          <div
            v-for="(w, i) in WEEKDAYS"
            :key="w"
            class="cal-weekday"
            :class="{ today: mode === 'week' && days[i] === today }"
            role="columnheader"
          >
            <span>{{ w }}</span>
          </div>
        </div>
        <div v-for="(weekDays, wi) in weeks" :key="wi" class="cal-week" role="row">
          <div
            v-for="day in weekDays"
            :key="day"
            class="cal-day"
            :class="{
              other: mode === 'month' && day.slice(0, 7) !== month.slice(0, 7),
              today: day === today,
              selected: day === selectedDay,
              hover: hoverDay === day,
            }"
            :data-day="day"
            role="gridcell"
            :aria-selected="day === selectedDay"
            :aria-current="day === today ? 'date' : undefined"
            @click="selectDay(day)"
          >
            <div class="cal-day-head">
              <button
                type="button"
                class="cal-day-btn cal-num"
                :aria-label="`Seleccionar ${dayAria(day)}`"
                :aria-pressed="day === selectedDay"
                @click.stop="selectDay(day)"
              >
                {{ dayNum(day) }}
              </button>
              <button
                type="button"
                class="icon-btn cal-add"
                :title="`Nueva tarea el ${dayNum(day)}`"
                :aria-label="`Nueva tarea el ${dayAria(day)}`"
                @click.stop="createOn(day)"
              >
                <Plus :size="13" />
              </button>
            </div>
            <div class="cal-items">
              <div
                v-for="t in visible(day)"
                :key="t.id"
                role="button"
                tabindex="0"
                class="cal-event"
                :class="{ done: t.is_done, dragging: drag?.moved && drag.task.id === t.id }"
                :style="{ '--c': t.status_color }"
                :title="taskTooltip(t)"
                :data-task-id="t.id"
                :data-task-title="t.title"
                :data-task-list="t.list_id"
                @pointerdown.prevent="onPointerDown($event, t, day)"
                @click.stop
                @keydown.enter.self.prevent="openTask(t.id)"
                @keydown.space.self.prevent="openTask(t.id)"
              >
                <span class="cal-event-dot" aria-hidden="true" />
                <span class="cal-event-title">{{ t.title }}</span>
                <CalendarRange
                  v-if="t.start_date && t.start_date !== t.due_date"
                  :size="11"
                  class="cal-event-range"
                  aria-hidden="true"
                />
                <TaskQuickEdit
                  :task="t"
                  :statuses="list.statuses"
                  :members="view.ctx.members"
                  :label="`Edición rápida de ${t.title}`"
                  @change="save(t, $event)"
                  @open="openTask(t.id)"
                />
              </div>
              <button
                v-if="extra(day)"
                type="button"
                class="cal-more"
                :aria-label="`Ver las ${tasksByDay.get(day)!.length} tareas del ${dayAria(day)}`"
                @click.stop="selectDay(day)"
              >
                +{{ extra(day) }} más
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>

    <aside class="cal-side">
      <section class="cal-side-section">
        <div class="cal-side-head" aria-live="polite">
          <span>{{ selectedLabel }}</span>
          <span class="count">{{ selectedTasks.length }}</span>
        </div>
        <p v-if="!selectedTasks.length" class="hint">Sin tareas para este día. Pulsa + en el calendario para crear una.</p>
        <div v-else class="cal-agenda">
          <div
            v-for="t in selectedTasks"
            :key="t.id"
            role="button"
            tabindex="0"
            class="cal-agenda-item"
            :class="{ done: t.is_done }"
            :style="{ '--c': t.status_color }"
            :data-task-id="t.id"
            :data-task-title="t.title"
            :data-task-list="t.list_id"
            @click="openTask(t.id)"
            @keydown.enter.self.prevent="openTask(t.id)"
            @keydown.space.self.prevent="openTask(t.id)"
          >
            <span class="cal-agenda-dot" aria-hidden="true" />
            <span class="cal-agenda-main">
              <span class="cal-agenda-title">{{ t.title }}</span>
              <span class="cal-agenda-meta">
                <StatusPill :name="t.status_name" :color="t.status_color" small />
                <span v-if="t.priority">{{ priorityInfo(t.priority).label }}</span>
                <span v-if="rangeText(t)">{{ rangeText(t) }}</span>
              </span>
            </span>
            <TaskQuickEdit
              :task="t"
              :statuses="list.statuses"
              :members="view.ctx.members"
              :label="`Edición rápida de ${t.title}`"
              @change="save(t, $event)"
              @open="openTask(t.id)"
            />
          </div>
        </div>
      </section>

      <section class="cal-side-section">
        <div class="cal-side-head">
          Sin fecha <span class="count">{{ unscheduled.length }}</span>
        </div>
        <p v-if="unscheduled.length" class="hint">Arrástralas a un día para programarlas.</p>
        <p v-else class="hint">Todas las tareas tienen fecha.</p>
        <div v-if="unscheduled.length" class="cal-loose-list">
          <div
            v-for="t in unscheduled"
            :key="t.id"
            role="button"
            tabindex="0"
            class="cal-loose-item"
            :style="{ '--c': t.status_color }"
            :title="taskTooltip(t)"
            :data-task-id="t.id"
            :data-task-title="t.title"
            :data-task-list="t.list_id"
            @pointerdown.prevent="onPointerDown($event, t, null)"
            @click.stop
            @keydown.enter.self.prevent="openTask(t.id)"
            @keydown.space.self.prevent="openTask(t.id)"
          >
            <span class="cal-agenda-dot" aria-hidden="true" />
            <span class="cal-loose-title">{{ t.title }}</span>
            <TaskQuickEdit
              :task="t"
              :statuses="list.statuses"
              :members="view.ctx.members"
              :label="`Edición rápida de ${t.title}`"
              @change="save(t, $event)"
              @open="openTask(t.id)"
            />
          </div>
        </div>
      </section>

      <div v-if="list.statuses.length" class="cal-legend">
        <span class="cal-legend-title">Estados</span>
        <span v-for="s in list.statuses" :key="s.id" class="cal-legend-item">
          <i :style="{ background: s.color }" aria-hidden="true" />{{ s.name }}
        </span>
      </div>
    </aside>

    <div
      v-if="drag?.moved"
      class="cal-ghost"
      :style="{ left: drag.x + 8 + 'px', top: drag.y + 8 + 'px', '--c': drag.task.status_color }"
    >
      <span class="cal-event-dot" aria-hidden="true" />{{ drag.task.title }}
    </div>
  </div>
</template>
