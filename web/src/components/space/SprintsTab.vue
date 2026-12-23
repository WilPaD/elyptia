<script setup lang="ts">
// Sprints del espacio: crear, ver progreso y burndown, y sus tareas.
import { computed, ref, watch } from 'vue'
import { Pencil, Plus, Trash2 } from '@lucide/vue'
import LineChart from '@/components/charts/LineChart.vue'
import DateTimePicker from '@/components/ui/DateTimePicker.vue'
import FormDialog from '@/components/ui/FormDialog.vue'
import StatusPill from '@/components/ui/StatusPill.vue'
import { confirmDelete } from '@/composables/dialog'
import { useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import { api } from '@/lib/api'
import { fmtDate, localToday } from '@/lib/format'
import type { Sprint, SprintReport, Task } from '@/lib/types'
import { addDays } from '@/lib/viewEngine'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ spaceId: number }>()
const ws = useWorkspace()
const { openTask } = useTaskNav()
const today = localToday()

const sprints = ref<Sprint[]>([])
const selectedId = ref<number | null>(null)
const report = ref<SprintReport | null>(null)
const tasks = ref<Task[]>([])

const isCurrent = (s: Sprint) => s.start_date <= today && today <= s.end_date

async function load() {
  sprints.value = (await guard(() => api.sprints(props.spaceId))) ?? []
  if (!sprints.value.some((s) => s.id === selectedId.value)) {
    selectedId.value = (sprints.value.find(isCurrent) ?? sprints.value[sprints.value.length - 1])?.id ?? null
  }
}

async function loadSelected() {
  const id = selectedId.value
  if (id === null) {
    report.value = null
    tasks.value = []
    return
  }
  const [r, t] = await Promise.all([
    guard(() => api.sprintReport(id)),
    guard(() => api.tasks({ sprint_id: id, include_done: true, limit: 500 })),
  ])
  report.value = r ?? null
  tasks.value = t ?? []
}

watch(() => props.spaceId, load, { immediate: true })
watch([selectedId, () => ws.remoteTick, () => ws.tasks], loadSelected, { immediate: true })

// ---------- Crear / editar ----------
const form = ref<{ id: number | null; name: string; start_date: string; end_date: string; goal: string } | null>(null)

function newSprint() {
  const last = sprints.value[sprints.value.length - 1]
  const start = last && last.end_date >= today ? addDays(last.end_date, 1) : today
  form.value = { id: null, name: `Sprint ${sprints.value.length + 1}`, start_date: start, end_date: addDays(start, 13), goal: '' }
}

function editSprint(s: Sprint) {
  form.value = { id: s.id, name: s.name, start_date: s.start_date, end_date: s.end_date, goal: s.goal }
}

async function save() {
  const f = form.value
  if (!f) return
  const body = { name: f.name, start_date: f.start_date, end_date: f.end_date, goal: f.goal }
  const s = await guard(() => (f.id === null ? api.createSprint(props.spaceId, body) : api.updateSprint(f.id, body)))
  if (!s) return
  form.value = null
  await load()
  selectedId.value = s.id
  await loadSelected()
}

async function remove(s: Sprint) {
  if (!(await confirmDelete(`¿Eliminar «${s.name}»?`, 'Las tareas no se borran; solo dejan de estar en el sprint.'))) return
  await guard(() => api.deleteSprint(s.id))
  await load()
}

const selected = computed(() => sprints.value.find((s) => s.id === selectedId.value) ?? null)
const pct = computed(() => (report.value && report.value.total ? Math.round((report.value.done / report.value.total) * 100) : 0))
const daysLeft = computed(() => {
  const s = selected.value
  if (!s || today > s.end_date) return null
  const [a, b] = [new Date(today), new Date(s.end_date)]
  return Math.round((b.getTime() - a.getTime()) / 86400000) + 1
})
</script>

<template>
  <div class="page">
    <div class="page-head">
      <div class="chip-list">
        <button v-for="s in sprints" :key="s.id" class="chip sprint-chip" :class="{ active: s.id === selectedId }" @click="selectedId = s.id">
          {{ s.name }}<StatusPill v-if="isCurrent(s)" name="En curso" color="var(--success)" small />
        </button>
      </div>
      <div class="spacer" />
      <button class="primary" @click="newSprint"><Plus :size="14" />Sprint</button>
    </div>

    <div v-if="!sprints.length" class="empty">
      <h2>Sin sprints</h2>
      <p>Agrupa el trabajo en periodos de una o dos semanas y sigue el avance con un burndown. Asigna tareas a un sprint desde la tarea (campo «Sprint»).</p>
      <button class="primary" @click="newSprint"><Plus :size="14" />Crear el primero</button>
    </div>

    <template v-else-if="selected && report">
      <div class="cards">
        <section class="wcard wide">
          <div class="wcard-head">
            {{ selected.name }}
            <span class="muted small">{{ fmtDate(selected.start_date) }} → {{ fmtDate(selected.end_date) }}</span>
            <span class="row-actions" style="opacity: 1">
              <button class="icon-btn" title="Editar sprint" @click="editSprint(selected)"><Pencil :size="14" /></button>
              <button class="icon-btn danger" title="Eliminar sprint" @click="remove(selected)"><Trash2 :size="14" /></button>
            </span>
          </div>
          <p v-if="selected.goal" style="margin-top: 0">🎯 {{ selected.goal }}</p>
          <div class="kpis">
            <div class="kpi"><strong>{{ pct }} %</strong><span>Completado</span></div>
            <div class="kpi"><strong>{{ report.done }}/{{ report.total }}</strong><span>{{ report.unit === 'points' ? 'Puntos' : 'Tareas' }}</span></div>
            <div class="kpi"><strong>{{ report.done_tasks }}/{{ report.total_tasks }}</strong><span>Tareas hechas</span></div>
            <div class="kpi"><strong>{{ daysLeft ?? '—' }}</strong><span>{{ daysLeft === null ? 'Terminado' : 'Días restantes' }}</span></div>
          </div>
        </section>
        <section class="wcard wide">
          <div class="wcard-head">Burndown <span class="muted small">({{ report.unit === 'points' ? 'puntos' : 'tareas' }} pendientes)</span></div>
          <LineChart
            :labels="report.burndown.map((b) => b.date.slice(8) + '/' + b.date.slice(5, 7))"
            :series="[
              { name: 'Ideal', color: 'var(--faint)', values: report.burndown.map((b) => b.ideal), dashed: true },
              { name: 'Pendiente', color: 'var(--accent)', values: report.burndown.map((b) => b.remaining) },
            ]"
          />
        </section>
        <section class="wcard wide">
          <div class="wcard-head">Tareas del sprint <span class="count">{{ tasks.length }}</span></div>
          <div class="task-links">
            <button v-for="t in tasks" :key="t.id" class="task-link" :class="{ done: t.is_done }" @click="openTask(t.id)">
              <span class="dot" :style="{ background: t.status_color }" />{{ t.title }}
              <span class="muted small" style="margin-left: auto">{{ t.list_name }}<template v-if="t.points"> · {{ t.points }} pts</template></span>
            </button>
          </div>
          <p v-if="!tasks.length" class="muted small">Ninguna tarea todavía. Ábrelas y elige este sprint en el campo «Sprint».</p>
        </section>
      </div>
    </template>
  </div>

  <FormDialog v-if="form" :title="form.id === null ? 'Nuevo sprint' : 'Editar sprint'" @close="form = null" @submit="save">
    <div class="form-grid">
      <label for="sp-name">Nombre</label><input id="sp-name" v-model="form.name" required />
      <label>Inicio</label>
      <DateTimePicker
        :model-value="form.start_date"
        label="Inicio del sprint"
        :clearable="false"
        :max="form.end_date"
        @update:model-value="form.start_date = $event"
      />
      <label>Fin</label>
      <DateTimePicker
        :model-value="form.end_date"
        label="Fin del sprint"
        :clearable="false"
        :min="form.start_date"
        @update:model-value="form.end_date = $event"
      />
      <label for="sp-goal">Objetivo</label><input id="sp-goal" v-model="form.goal" placeholder="Opcional" />
    </div>
  </FormDialog>
</template>
