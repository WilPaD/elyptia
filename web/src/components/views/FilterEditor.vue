<script setup lang="ts">
import { computed } from 'vue'
import { Plus, X } from '@lucide/vue'
import DateTimePicker from '@/components/ui/DateTimePicker.vue'
import { PRIORITIES } from '@/lib/format'
import type { Filter, FilterField } from '@/lib/types'
import { opsFor } from '@/lib/viewEngine'
import { useView } from '@/stores/view'

const view = useView()

const fieldOptions = computed(() => [
  { value: 'status', label: 'Estado' },
  { value: 'priority', label: 'Prioridad' },
  { value: 'assignee', label: 'Responsable' },
  { value: 'due', label: 'Fecha límite' },
  { value: 'tag', label: 'Etiqueta' },
  ...view.ctx.fields.map((f) => ({ value: `cf:${f.id}`, label: f.name })),
])

function fieldOf(f: Filter) {
  return f.field.startsWith('cf:') ? view.ctx.fields.find((x) => `cf:${x.id}` === f.field) : undefined
}

function add() {
  view.config.filters.push({ field: 'status', op: 'is', value: [] })
}

function setField(f: Filter, field: FilterField) {
  f.field = field
  f.op = opsFor(field)[0]?.op ?? 'is'
  f.value = ['status', 'priority', 'assignee'].includes(field) ? [] : undefined
}

function setOp(f: Filter, op: string) {
  f.op = op
  if (!opsFor(f.field).find((o) => o.op === op)?.needsValue) f.value = undefined
}

function needsValue(f: Filter) {
  return opsFor(f.field).find((o) => o.op === f.op)?.needsValue ?? false
}

/** Casillas de selección múltiple (estados, prioridades, responsables). */
function choices(f: Filter): { value: number | string; label: string; color?: string }[] {
  switch (f.field) {
    case 'status':
      return view.ctx.statuses.map((s) => ({ value: s.id, label: s.name, color: s.color }))
    case 'priority':
      return PRIORITIES.map((p) => ({ value: p.value, label: p.label, color: p.color }))
    case 'assignee':
      return [{ value: 'me', label: 'Yo' }, ...view.ctx.members.map((m) => ({ value: m.id, label: m.name }))]
  }
  return []
}

function toggleChoice(f: Filter, v: number | string) {
  const list = Array.isArray(f.value) ? [...f.value] : []
  const i = list.indexOf(v)
  if (i >= 0) list.splice(i, 1)
  else list.push(v)
  f.value = list
}

function isChosen(f: Filter, v: number | string) {
  return Array.isArray(f.value) && f.value.includes(v)
}
</script>

<template>
  <div class="filter-editor">
    <div v-if="view.config.filters.length > 1" class="filter-match">
      Mostrar tareas que cumplan
      <select v-model="view.config.match">
        <option value="all">todos</option>
        <option value="any">alguno</option>
      </select>
      de los filtros
    </div>
    <div v-for="(f, i) in view.config.filters" :key="i" class="filter-row">
      <div class="filter-line">
        <select :value="f.field" @change="setField(f, ($event.target as HTMLSelectElement).value as FilterField)">
          <option v-for="o in fieldOptions" :key="o.value" :value="o.value">{{ o.label }}</option>
        </select>
        <select :value="f.op" @change="setOp(f, ($event.target as HTMLSelectElement).value)">
          <option v-for="o in opsFor(f.field)" :key="o.op" :value="o.op">{{ o.label }}</option>
        </select>
        <button class="icon-btn" title="Quitar filtro" @click="view.config.filters.splice(i, 1)"><X :size="14" /></button>
      </div>
      <template v-if="needsValue(f)">
        <div v-if="choices(f).length" class="filter-choices">
          <label v-for="c in choices(f)" :key="String(c.value)" class="chip-check">
            <input type="checkbox" :checked="isChosen(f, c.value)" @change="toggleChoice(f, c.value)" />
            <span v-if="c.color" class="dot" :style="{ background: c.color }" />{{ c.label }}
          </label>
        </div>
        <DateTimePicker
          v-else-if="f.field === 'due'"
          :model-value="typeof f.value === 'string' ? f.value : ''"
          label="Fecha límite"
          placeholder="Fecha"
          @update:model-value="f.value = $event"
        />
        <select
          v-else-if="fieldOf(f)?.kind === 'select'"
          v-model="f.value"
          class="filter-value"
        >
          <option v-for="o in fieldOf(f)!.options" :key="o.id" :value="o.id">{{ o.name }}</option>
        </select>
        <select v-else-if="fieldOf(f)?.kind === 'person'" v-model.number="f.value" class="filter-value">
          <option v-for="m in view.ctx.members" :key="m.id" :value="m.id">{{ m.name }}</option>
        </select>
        <input
          v-else-if="fieldOf(f)?.kind === 'number'"
          v-model.number="f.value"
          type="number"
          class="filter-value"
        />
        <DateTimePicker
          v-else-if="fieldOf(f)?.kind === 'date'"
          :model-value="typeof f.value === 'string' ? f.value : ''"
          :label="fieldOf(f)?.name ?? 'Fecha'"
          placeholder="Fecha"
          @update:model-value="f.value = $event"
        />
        <input v-else v-model="f.value" class="filter-value" placeholder="Valor" />
      </template>
    </div>
    <button class="add-inline" @click="add"><Plus :size="14" />Añadir filtro</button>
  </div>
</template>
