<script setup lang="ts">
// Configuración de un widget: título, tamaño, filtros propios y rango.
import { computed, ref, watch } from 'vue'
import { Flag, SlidersHorizontal } from '@lucide/vue'
import PopoverMenu from '@/components/ui/PopoverMenu.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import type { SelectOption } from '@/components/ui/select'
import { RANGE_OF, widgetInfo } from '@/lib/dashboard'
import { PRIORITIES } from '@/lib/format'
import type { SpaceTree, Widget } from '@/lib/types'

const props = defineProps<{ widget: Widget; space: SpaceTree | null }>()
const emit = defineEmits<{ save: [Widget] }>()

const open = ref(false)
const draft = ref<Widget>({ ...props.widget })
watch(open, (o) => {
  if (o) draft.value = { ...props.widget }
})

const range = () => RANGE_OF[draft.value.type]

const sizeOptions: SelectOption[] = [
  { value: undefined, label: 'Automático' },
  { value: 'sm', label: 'Pequeño' },
  { value: 'md', label: 'Mediano' },
  { value: 'lg', label: 'Todo el ancho' },
]
const listOptions = computed<SelectOption[]>(() => [
  { value: undefined, label: 'La del panel' },
  ...(props.space?.lists ?? []).map((l) => ({ value: l.id, label: l.name })),
])
const assigneeOptions = computed<SelectOption[]>(() => [
  { value: undefined, label: 'Cualquiera' },
  { value: 'me', label: 'Yo' },
  ...(props.space?.members ?? []).map((m) => ({ value: m.username, label: m.name })),
])
const priorityOptions: SelectOption[] = [
  { value: undefined, label: 'Cualquiera' },
  ...PRIORITIES.filter((p) => p.value > 0).map((p) => ({ value: p.value, label: p.label, icon: Flag, color: p.color })),
]
const weeksOptions: SelectOption[] = [
  { value: undefined, label: '8 (por defecto)' },
  { value: 4, label: '4' },
  { value: 12, label: '12' },
  { value: 26, label: '26' },
  { value: 52, label: '52' },
]
const daysOptions: SelectOption[] = [
  { value: undefined, label: 'Todo' },
  { value: 7, label: 'Últimos 7 días' },
  { value: 30, label: 'Últimos 30 días' },
  { value: 90, label: 'Últimos 90 días' },
  { value: 365, label: 'Último año' },
]
const optionalNumber = (v: unknown): number | undefined =>
  v === null || v === undefined || v === '' ? undefined : Number(v)

function setSize(v: unknown) {
  draft.value.size = v === 'sm' || v === 'md' || v === 'lg' ? v : undefined
}
function setList(v: unknown) {
  draft.value.list_id = optionalNumber(v)
}
function setAssignee(v: unknown) {
  draft.value.assignee = v === null || v === undefined ? undefined : String(v)
}
function setPriority(v: unknown) {
  draft.value.priority = optionalNumber(v)
}
function setWeeks(v: unknown) {
  draft.value.weeks = optionalNumber(v)
}
function setDays(v: unknown) {
  draft.value.days = optionalNumber(v)
}

function save() {
  const w: Widget = { ...draft.value }
  // Lo vacío no se guarda (así el widget sigue los filtros del panel).
  if (!w.title?.trim()) delete w.title
  if (w.list_id === null || w.list_id === undefined) delete w.list_id
  if (!w.assignee) delete w.assignee
  if (!w.tag?.trim()) delete w.tag
  if (w.priority === undefined || w.priority === null || Number.isNaN(w.priority)) delete w.priority
  if (!w.weeks) delete w.weeks
  if (!w.days) delete w.days
  if (!w.size) delete w.size
  emit('save', w)
  open.value = false
}
</script>

<template>
  <PopoverMenu v-model:open="open" width="300px" align="right">
    <template #trigger="{ toggle }">
      <button class="icon-btn" title="Configurar widget" @click="toggle"><SlidersHorizontal :size="14" /></button>
    </template>
    <form class="stack-form pad" @submit.prevent="save">
      <label>
        Título
        <input v-model="draft.title" :placeholder="widgetInfo(draft.type).title" />
      </label>
      <div class="form-field">
        <span>Tamaño</span>
        <SelectMenu :model-value="draft.size" :options="sizeOptions" label="Tamaño" @update:model-value="setSize" />
      </div>
      <template v-if="draft.type !== 'sprint'">
        <div class="form-field">
          <span>Lista</span>
          <SelectMenu :model-value="draft.list_id ?? undefined" :options="listOptions" label="Lista" @update:model-value="setList" />
        </div>
        <div class="form-field">
          <span>Responsable</span>
          <SelectMenu :model-value="draft.assignee" :options="assigneeOptions" label="Responsable" @update:model-value="setAssignee" />
        </div>
        <label>
          Etiqueta
          <input v-model="draft.tag" placeholder="Cualquiera" />
        </label>
        <div class="form-field">
          <span>Prioridad</span>
          <SelectMenu :model-value="draft.priority" :options="priorityOptions" label="Prioridad" @update:model-value="setPriority" />
        </div>
        <div v-if="range() === 'weeks'" class="form-field">
          <span>Semanas</span>
          <SelectMenu :model-value="draft.weeks" :options="weeksOptions" label="Semanas" @update:model-value="setWeeks" />
        </div>
        <div v-if="range() === 'days'" class="form-field">
          <span>Tiempo registrado</span>
          <SelectMenu :model-value="draft.days" :options="daysOptions" label="Tiempo registrado" @update:model-value="setDays" />
        </div>
      </template>
      <div><button class="primary">Guardar</button></div>
    </form>
  </PopoverMenu>
</template>
