<script setup lang="ts">
// Configuración de un widget: título, tamaño, filtros propios y rango.
import { ref, watch } from 'vue'
import { SlidersHorizontal } from '@lucide/vue'
import PopoverMenu from '@/components/ui/PopoverMenu.vue'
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
      <label>
        Tamaño
        <select v-model="draft.size">
          <option :value="undefined">Automático</option>
          <option value="sm">Pequeño</option>
          <option value="md">Mediano</option>
          <option value="lg">Todo el ancho</option>
        </select>
      </label>
      <template v-if="draft.type !== 'sprint'">
        <label>
          Lista
          <select v-model="draft.list_id">
            <option :value="undefined">La del panel</option>
            <option v-for="l in space?.lists ?? []" :key="l.id" :value="l.id">{{ l.name }}</option>
          </select>
        </label>
        <label>
          Responsable
          <select v-model="draft.assignee">
            <option :value="undefined">Cualquiera</option>
            <option value="me">Yo</option>
            <option v-for="m in space?.members ?? []" :key="m.id" :value="m.username">{{ m.name }}</option>
          </select>
        </label>
        <label>
          Etiqueta
          <input v-model="draft.tag" placeholder="Cualquiera" />
        </label>
        <label>
          Prioridad
          <select v-model="draft.priority">
            <option :value="undefined">Cualquiera</option>
            <option v-for="p in PRIORITIES" :key="p.value" :value="p.value">{{ p.label }}</option>
          </select>
        </label>
        <label v-if="range() === 'weeks'">
          Semanas
          <select v-model="draft.weeks">
            <option :value="undefined">8 (por defecto)</option>
            <option :value="4">4</option>
            <option :value="12">12</option>
            <option :value="26">26</option>
            <option :value="52">52</option>
          </select>
        </label>
        <label v-if="range() === 'days'">
          Tiempo registrado
          <select v-model="draft.days">
            <option :value="undefined">Todo</option>
            <option :value="7">Últimos 7 días</option>
            <option :value="30">Últimos 30 días</option>
            <option :value="90">Últimos 90 días</option>
            <option :value="365">Último año</option>
          </select>
        </label>
      </template>
      <div><button class="primary">Guardar</button></div>
    </form>
  </PopoverMenu>
</template>
