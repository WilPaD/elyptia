<script setup lang="ts">
import { computed, ref } from 'vue'
import { ArrowDownUp, Columns3, Filter as FilterIcon, Layers, Save, Search, Undo2 } from '@lucide/vue'
import AppCheckbox from '@/components/ui/AppCheckbox.vue'
import AppRadio from '@/components/ui/AppRadio.vue'
import PopoverMenu from '@/components/ui/PopoverMenu.vue'
import FilterEditor from './FilterEditor.vue'
import { ask } from '@/composables/dialog'
import { useTaskNav } from '@/composables/navigation'
import { guard, toast } from '@/composables/toast'
import type { GroupBy, SortField } from '@/lib/types'
import { BASE_COLUMNS, columnLabel } from '@/lib/viewEngine'
import { useView } from '@/stores/view'
import { useWorkspace } from '@/stores/workspace'

defineProps<{ search: string }>()
const emit = defineEmits<{ 'update:search': [string] }>()

const view = useView()
const ws = useWorkspace()
const { goToSavedView } = useTaskNav()

const filterOpen = ref(false)
const sortOpen = ref(false)
const groupOpen = ref(false)
const columnsOpen = ref(false)

const fields = computed(() => view.ctx.fields)
const activeFilters = computed(
  () =>
    view.config.filters.filter((f) => {
      const v = f.value
      return !(Array.isArray(v) && v.length === 0) && v !== ''
    }).length,
)

const sortOptions = computed<{ value: SortField; label: string }[]>(() => [
  { value: 'manual', label: 'Manual' },
  { value: 'title', label: 'Nombre' },
  { value: 'priority', label: 'Prioridad' },
  { value: 'due_date', label: 'Fecha límite' },
  { value: 'start_date', label: 'Fecha de inicio' },
  { value: 'created_at', label: 'Creación' },
  { value: 'updated_at', label: 'Última actualización' },
  ...fields.value.map((f) => ({ value: `cf:${f.id}` as SortField, label: f.name })),
])

const groupOptions = computed<{ value: GroupBy; label: string }[]>(() => [
  { value: 'status', label: 'Estado' },
  { value: 'priority', label: 'Prioridad' },
  { value: 'assignee', label: 'Responsable' },
  { value: 'due', label: 'Fecha límite' },
  ...fields.value
    .filter((f) => ['select', 'checkbox', 'person', 'text'].includes(f.kind))
    .map((f) => ({ value: `cf:${f.id}` as GroupBy, label: f.name })),
  { value: 'none', label: 'Sin agrupar' },
])

const allColumns = computed(() => [...BASE_COLUMNS, ...fields.value.map((f) => `cf:${f.id}`)])
const sortLabel = computed(() => sortOptions.value.find((o) => o.value === view.config.sort.field)?.label ?? 'Manual')
const groupLabel = computed(() => groupOptions.value.find((o) => o.value === view.config.group)?.label ?? '')

function toggleColumn(col: string) {
  const cols = view.config.columns
  const i = cols.indexOf(col)
  if (i >= 0) cols.splice(i, 1)
  else cols.push(col)
}

function setSortField(value: string | number | boolean) {
  view.config.sort.field = String(value) as SortField
}

function setSortDir(value: string | number | boolean) {
  view.config.sort.dir = value === 'desc' ? 'desc' : 'asc'
}

function setGroup(value: string | number | boolean) {
  view.config.group = String(value) as GroupBy
}

async function saveAs() {
  const name = await ask('Nombre de la vista', view.saved ? `${view.saved.name} (copia)` : '')
  if (!name) return
  const created = await guard(() => view.saveAs(name))
  if (created) {
    toast(`Vista «${created.name}» guardada`)
    goToSavedView(created.list_id, created.id)
  }
}

async function saveChanges() {
  await guard(() => view.saveChanges())
  toast('Vista actualizada')
}

void ws
</script>

<template>
  <div class="toolbar">
    <label class="search">
      <Search :size="14" />
      <input
        id="search"
        :value="search"
        type="search"
        placeholder="Buscar tareas…"
        aria-label="Buscar tareas"
        @input="emit('update:search', ($event.target as HTMLInputElement).value)"
      />
    </label>

    <div class="toolbar-tools">
    <PopoverMenu v-model:open="filterOpen" width="420px">
      <template #trigger="{ toggle }">
        <button class="tool-btn" :class="{ on: activeFilters }" @click="toggle">
          <FilterIcon :size="14" />Filtro<span v-if="activeFilters" class="tool-count">{{ activeFilters }}</span>
        </button>
      </template>
      <FilterEditor />
    </PopoverMenu>

    <PopoverMenu v-model:open="sortOpen" width="240px">
      <template #trigger="{ toggle }">
        <button class="tool-btn" :class="{ on: view.config.sort.field !== 'manual' }" @click="toggle">
          <ArrowDownUp :size="14" />{{ view.config.sort.field === 'manual' ? 'Ordenar' : sortLabel }}
        </button>
      </template>
      <div class="menu-list">
        <AppRadio
          v-for="o in sortOptions"
          :key="o.value"
          variant="menu"
          :model-value="view.config.sort.field"
          :value="o.value"
          :label="o.label"
          @update:model-value="setSortField"
        />
        <div v-if="view.config.sort.field !== 'manual'" class="menu-sep">
          <AppRadio variant="menu" :model-value="view.config.sort.dir" value="asc" label="Ascendente" @update:model-value="setSortDir" />
          <AppRadio variant="menu" :model-value="view.config.sort.dir" value="desc" label="Descendente" @update:model-value="setSortDir" />
        </div>
      </div>
    </PopoverMenu>

    <PopoverMenu v-if="view.kind === 'list' || view.kind === 'table'" v-model:open="groupOpen" width="220px">
      <template #trigger="{ toggle }">
        <button class="tool-btn" @click="toggle"><Layers :size="14" />Agrupar: {{ groupLabel }}</button>
      </template>
      <div class="menu-list" role="radiogroup" aria-label="Agrupar por">
        <AppRadio
          v-for="o in groupOptions"
          :key="o.value"
          variant="menu"
          :model-value="view.config.group"
          :value="o.value"
          :label="o.label"
          @update:model-value="setGroup"
        />
      </div>
    </PopoverMenu>

    <PopoverMenu v-if="view.kind === 'table'" v-model:open="columnsOpen" width="220px">
      <template #trigger="{ toggle }">
        <button class="tool-btn" @click="toggle"><Columns3 :size="14" />Columnas</button>
      </template>
      <div class="menu-list">
        <AppCheckbox
          v-for="c in allColumns"
          :key="c"
          variant="menu"
          :model-value="view.config.columns.includes(c)"
          :label="columnLabel(c, fields)"
          @update:model-value="toggleColumn(c)"
        />
      </div>
    </PopoverMenu>

    <AppCheckbox v-model="view.config.showClosed" label="Cerradas" size="sm" class="tool-check" />

    <div class="toolbar-end">
      <template v-if="view.dirty">
        <button class="ghost" title="Descartar cambios" @click="view.reset()"><Undo2 :size="14" /></button>
        <button class="ghost" @click="saveChanges"><Save :size="14" />Guardar cambios</button>
      </template>
      <button class="ghost" title="Guardar como vista nueva" @click="saveAs"><Save :size="14" />Guardar vista</button>
    </div>
    </div>
    <div class="toolbar-primary"><slot /></div>
  </div>
</template>
