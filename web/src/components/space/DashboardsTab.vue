<script setup lang="ts">
// Paneles del espacio: widgets con estadísticas. Sin paneles guardados se muestra uno por defecto,
// que se guarda en cuanto se personaliza.
import { computed, ref, watch } from 'vue'
import { Pencil, Plus, Trash2, X } from '@lucide/vue'
import PopoverMenu from '@/components/ui/PopoverMenu.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import type { SelectOption } from '@/components/ui/select'
import { ask, confirmDelete } from '@/composables/dialog'
import { guard } from '@/composables/toast'
import { api } from '@/lib/api'
import { DEFAULT_WIDGETS, WIDGETS, sizeClass, widgetInfo } from '@/lib/dashboard'
import { priorityInfo } from '@/lib/format'
import type { Dashboard, SpaceStats, Sprint, Widget } from '@/lib/types'
import { useWorkspace } from '@/stores/workspace'
import DashboardWidget from './DashboardWidget.vue'
import WidgetSettings from './WidgetSettings.vue'

const props = defineProps<{ spaceId: number }>()
const ws = useWorkspace()

const dashboards = ref<Dashboard[]>([])
const activeId = ref<number | null>(null)
const stats = ref<SpaceStats | null>(null)
const sprints = ref<Sprint[]>([])
const listId = ref<number | null>(null)
const addOpen = ref(false)

const space = computed(() => ws.findSpace(props.spaceId))
const scopeOptions = computed<SelectOption[]>(() => [
  { value: null, label: 'Todo el espacio' },
  ...(space.value?.lists ?? []).map((l) => ({ value: l.id, label: l.name })),
])
const active = computed(() => dashboards.value.find((d) => d.id === activeId.value) ?? null)
const widgets = computed<Widget[]>(() => active.value?.widgets ?? DEFAULT_WIDGETS)

async function load() {
  const [d, sp] = await Promise.all([guard(() => api.dashboards(props.spaceId)), guard(() => api.sprints(props.spaceId))])
  dashboards.value = d ?? []
  sprints.value = sp ?? []
  if (!dashboards.value.some((x) => x.id === activeId.value)) activeId.value = dashboards.value[0]?.id ?? null
}

async function loadStats() {
  stats.value = (await guard(() => api.stats(props.spaceId, listId.value === null ? {} : { list_id: listId.value }))) ?? stats.value
}

watch(() => props.spaceId, () => {
  listId.value = null
  void load()
}, { immediate: true })
watch([() => props.spaceId, listId, () => ws.remoteTick, () => ws.tasks], loadStats, { immediate: true })

/** Guarda los widgets (crea el panel si era el de por defecto). */
async function saveWidgets(next: Widget[]) {
  if (active.value) {
    const d = await guard(() => api.updateDashboard(active.value!.id, { widgets: next }))
    if (d) dashboards.value = dashboards.value.map((x) => (x.id === d.id ? d : x))
  } else {
    const d = await guard(() => api.createDashboard(props.spaceId, { name: 'Resumen', widgets: next }))
    if (d) {
      dashboards.value.push(d)
      activeId.value = d.id
    }
  }
}

function addWidget(w: Widget) {
  addOpen.value = false
  void saveWidgets([...widgets.value, w])
}

function updateWidget(i: number, w: Widget) {
  void saveWidgets(widgets.value.map((x, j) => (j === i ? w : x)))
}

/** «Casa · Yo · #web · urgente»: los filtros propios del widget. */
function filtersOf(w: Widget): string {
  const parts: string[] = []
  if (w.list_id) parts.push(space.value?.lists.find((l) => l.id === w.list_id)?.name ?? 'lista')
  if (w.assignee) parts.push(w.assignee === 'me' ? 'yo' : (space.value?.members.find((m) => m.username === w.assignee)?.name ?? w.assignee))
  if (w.tag) parts.push(`#${w.tag}`)
  if (w.priority !== undefined) parts.push(priorityInfo(w.priority).label.toLowerCase())
  if (w.weeks) parts.push(`${w.weeks} semanas`)
  if (w.days) parts.push(`últimos ${w.days} días`)
  return parts.join(' · ')
}

function removeWidget(i: number) {
  void saveWidgets(widgets.value.filter((_, j) => j !== i))
}

async function newDashboard() {
  const name = await ask('Nuevo panel', 'Panel')
  if (!name) return
  const d = await guard(() => api.createDashboard(props.spaceId, { name, widgets: DEFAULT_WIDGETS }))
  if (d) {
    dashboards.value.push(d)
    activeId.value = d.id
  }
}

async function rename() {
  if (!active.value) return
  const name = await ask('Renombrar panel', active.value.name)
  if (!name) return
  const d = await guard(() => api.updateDashboard(active.value!.id, { name }))
  if (d) dashboards.value = dashboards.value.map((x) => (x.id === d.id ? d : x))
}

async function remove() {
  if (!active.value || !(await confirmDelete(`¿Eliminar el panel «${active.value.name}»?`, 'Los datos no se borran, solo el panel.'))) return
  await guard(() => api.deleteDashboard(active.value!.id))
  await load()
}

const titleOf = (w: Widget) => {
  if (w.title) return w.title
  if (w.type === 'sprint') return `Sprint: ${sprints.value.find((s) => s.id === w.sprint_id)?.name ?? '—'}`
  return widgetInfo(w.type).title
}
</script>

<template>
  <div class="page">
    <div class="page-head">
      <div class="chip-list">
        <button v-for="d in dashboards" :key="d.id" class="chip" :class="{ active: d.id === activeId }" @click="activeId = d.id">
          {{ d.name }}
        </button>
        <span v-if="!dashboards.length" class="chip active">Resumen</span>
        <button class="chip" title="Nuevo panel" @click="newDashboard"><Plus :size="13" />Panel</button>
      </div>
      <div class="spacer" />
      <SelectMenu
        :model-value="listId"
        :options="scopeOptions"
        label="Ámbito"
        variant="inline"
        @update:model-value="listId = $event === null || $event === undefined ? null : Number($event)"
      />
      <PopoverMenu v-model:open="addOpen" width="230px" align="right">
        <template #trigger>
          <button class="ghost" @click="addOpen = !addOpen"><Plus :size="14" />Widget</button>
        </template>
        <div class="menu-list">
          <template v-for="w in WIDGETS" :key="w.type">
            <template v-if="w.type === 'sprint'">
              <button v-for="sp in sprints" :key="`s${sp.id}`" class="menu-item" @click="addWidget({ type: 'sprint', sprint_id: sp.id })">
                Sprint: {{ sp.name }}
              </button>
            </template>
            <button v-else class="menu-item" @click="addWidget({ type: w.type })">{{ w.title }}</button>
          </template>
        </div>
      </PopoverMenu>
      <template v-if="active">
        <button class="icon-btn" title="Renombrar panel" @click="rename"><Pencil :size="14" /></button>
        <button class="icon-btn danger" title="Eliminar panel" @click="remove"><Trash2 :size="14" /></button>
      </template>
    </div>

    <div v-if="stats" class="cards">
      <section v-for="(w, i) in widgets" :key="i" class="wcard" :class="sizeClass(w)">
        <div class="wcard-head">
          {{ titleOf(w) }}
          <span v-if="filtersOf(w)" class="wcard-filters">{{ filtersOf(w) }}</span>
          <span class="row-actions">
            <WidgetSettings :widget="w" :space="space" @save="updateWidget(i, $event)" />
            <button class="icon-btn" title="Quitar widget" @click="removeWidget(i)"><X :size="14" /></button>
          </span>
        </div>
        <DashboardWidget :widget="w" :stats="stats" :space-id="spaceId" :panel-list="listId" />
      </section>
    </div>
    <div v-if="stats && !widgets.length" class="empty">
      <h2>Panel sin widgets</h2>
      <p>Este panel está vacío. Añade un widget para ver resúmenes, gráficos o tareas vencidas.</p>
      <button class="primary" @click="addOpen = true"><Plus :size="14" />Añadir widget</button>
    </div>
  </div>
</template>
