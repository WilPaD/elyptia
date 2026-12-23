<script setup lang="ts">
// Un widget de un panel. Los datos vienen de las estadísticas del espacio (o del informe del sprint).
import { computed, ref, watch } from 'vue'
import BarList from '@/components/charts/BarList.vue'
import DonutChart from '@/components/charts/DonutChart.vue'
import LineChart from '@/components/charts/LineChart.vue'
import { useTaskNav } from '@/composables/navigation'
import { api } from '@/lib/api'
import { hasOwnFilters, widgetQuery } from '@/lib/dashboard'
import { fmtDuration } from '@/lib/format'
import type { SpaceStats, SprintReport, Widget } from '@/lib/types'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ widget: Widget; stats: SpaceStats; spaceId: number; panelList: number | null }>()
const { openTask } = useTaskNav()
const ws = useWorkspace()

const report = ref<SprintReport | null>(null)
watch(
  () => [props.widget.type, props.widget.sprint_id, ws.remoteTick, props.stats],
  async () => {
    report.value =
      props.widget.type === 'sprint' && props.widget.sprint_id ? await api.sprintReport(props.widget.sprint_id).catch(() => null) : null
  },
  { immediate: true },
)

/** Con filtros propios, el widget pide sus estadísticas; si no, usa las del panel. */
const own = ref<SpaceStats | null>(null)
watch(
  () => [JSON.stringify(props.widget), props.panelList, ws.remoteTick, props.stats],
  async () => {
    own.value = hasOwnFilters(props.widget) ? await api.stats(props.spaceId, widgetQuery(props.widget, props.panelList)).catch(() => null) : null
  },
  { immediate: true },
)

const bars = (items: SpaceStats['by_status']) => items.map((i) => ({ label: i.label, value: i.count, color: i.color }))
const s = computed(() => own.value ?? props.stats)
</script>

<template>
  <div v-if="widget.type === 'totals'" class="kpis">
    <div class="kpi"><strong>{{ s.totals.open }}</strong><span>Abiertas</span></div>
    <div class="kpi"><strong>{{ s.totals.done }}</strong><span>Hechas</span></div>
    <div class="kpi" :class="{ bad: s.totals.overdue > 0 }"><strong>{{ s.totals.overdue }}</strong><span>Vencidas</span></div>
    <div class="kpi"><strong>{{ s.totals.due_this_week }}</strong><span>Vencen en 7 días</span></div>
    <div v-if="s.totals.points_open || s.totals.points_done" class="kpi">
      <strong>{{ s.totals.points_done }}/{{ s.totals.points_open + s.totals.points_done }}</strong><span>Puntos hechos</span>
    </div>
    <div class="kpi"><strong>{{ fmtDuration(s.totals.time_seconds) || '0 min' }}</strong><span>Tiempo registrado</span></div>
  </div>

  <DonutChart v-else-if="widget.type === 'by_status'" :items="bars(s.by_status)" />
  <BarList v-else-if="widget.type === 'by_priority'" :items="bars(s.by_priority)" />
  <BarList v-else-if="widget.type === 'by_assignee'" :items="bars(s.by_assignee)" />
  <BarList v-else-if="widget.type === 'by_list'" :items="bars(s.by_list)" />
  <LineChart
    v-else-if="widget.type === 'completed_per_week'"
    :labels="s.completed_per_week.map((w) => w.label)"
    :series="[{ name: 'Completadas', color: 'var(--success)', values: s.completed_per_week.map((w) => w.count), bars: true }]"
    :height="180"
  />
  <BarList
    v-else-if="widget.type === 'time_by_task'"
    :items="s.time_by_task.map((t) => ({ label: t.label, value: t.count, color: 'var(--accent)' }))"
    :format="fmtDuration"
  />
  <div v-else-if="widget.type === 'overdue'" class="task-links">
    <button v-for="t in s.overdue" :key="t.id" class="task-link" @click="openTask(t.id)">
      <span class="dot" :style="{ background: t.status_color }" />{{ t.title }}
    </button>
    <p v-if="!s.overdue.length" class="muted small">Nada vencido. 🎉</p>
  </div>
  <template v-else-if="widget.type === 'sprint'">
    <template v-if="report">
      <div class="progress" :title="`${report.done} de ${report.total}`">
        <span :style="{ width: `${report.total ? (report.done / report.total) * 100 : 0}%` }" />
      </div>
      <p class="muted small">
        {{ report.done }} de {{ report.total }} {{ report.unit === 'points' ? 'puntos' : 'tareas' }} ·
        {{ report.done_tasks }}/{{ report.total_tasks }} tareas hechas
      </p>
      <LineChart
        :labels="report.burndown.map((b) => b.date.slice(8) + '/' + b.date.slice(5, 7))"
        :series="[
          { name: 'Ideal', color: 'var(--faint)', values: report.burndown.map((b) => b.ideal), dashed: true },
          { name: 'Pendiente', color: 'var(--accent)', values: report.burndown.map((b) => b.remaining) },
        ]"
        :height="180"
      />
    </template>
    <p v-else class="muted small">Elige un sprint en la página de Sprints o crea uno.</p>
  </template>
</template>
