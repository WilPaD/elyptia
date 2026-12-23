<script setup lang="ts">
import { computed } from 'vue'
import { Plus, X } from '@lucide/vue'
import AppCheckbox from '@/components/ui/AppCheckbox.vue'
import DateTimePicker from '@/components/ui/DateTimePicker.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import type { SelectOption } from '@/components/ui/select'
import { PRIORITIES } from '@/lib/format'
import type { Filter, FilterField } from '@/lib/types'
import { opsFor } from '@/lib/viewEngine'
import { useView } from '@/stores/view'

const view = useView()

const fieldOptions = computed<SelectOption[]>(() => [
  { value: 'status', label: 'Estado' },
  { value: 'priority', label: 'Prioridad' },
  { value: 'assignee', label: 'Responsable' },
  { value: 'due', label: 'Fecha límite' },
  { value: 'tag', label: 'Etiqueta' },
  ...view.ctx.fields.map((f) => ({ value: `cf:${f.id}`, label: f.name })),
])

const matchOptions: SelectOption[] = [
  { value: 'all', label: 'todos' },
  { value: 'any', label: 'alguno' },
]
const memberOptions = computed<SelectOption[]>(() => view.ctx.members.map((m) => ({ value: m.id, label: m.name })))
function opOptions(f: Filter): SelectOption[] {
  return opsFor(f.field).map((o) => ({ value: o.op, label: o.label }))
}
function valueOptions(f: Filter): SelectOption[] {
  const field = fieldOf(f)
  return field?.kind === 'select' ? field.options.map((o) => ({ value: o.id, label: o.name })) : []
}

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

function toggleChoice(f: Filter, v: number | string, on: boolean) {
  const list = Array.isArray(f.value) ? [...f.value] : []
  f.value = on ? [...new Set([...list, v])] : list.filter((x) => x !== v)
}

function isChosen(f: Filter, v: number | string) {
  return Array.isArray(f.value) && f.value.includes(v)
}
</script>

<template>
  <div class="filter-editor">
    <div v-if="view.config.filters.length > 1" class="filter-match">
      Mostrar tareas que cumplan
      <SelectMenu
        :model-value="view.config.match"
        :options="matchOptions"
        label="Coincidencia"
        variant="inline"
        @update:model-value="view.config.match = $event === 'any' ? 'any' : 'all'"
      />
      de los filtros
    </div>
    <div v-for="(f, i) in view.config.filters" :key="i" class="filter-row">
      <div class="filter-line">
        <SelectMenu
          :model-value="f.field"
          :options="fieldOptions"
          label="Campo"
          variant="inline"
          @update:model-value="setField(f, String($event) as FilterField)"
        />
        <SelectMenu
          :model-value="f.op"
          :options="opOptions(f)"
          label="Operador"
          variant="inline"
          @update:model-value="setOp(f, String($event))"
        />
        <button class="icon-btn" title="Quitar filtro" @click="view.config.filters.splice(i, 1)"><X :size="14" /></button>
      </div>
      <template v-if="needsValue(f)">
        <div v-if="choices(f).length" class="filter-choices">
          <AppCheckbox
            v-for="c in choices(f)"
            :key="String(c.value)"
            variant="chip"
            size="sm"
            :model-value="isChosen(f, c.value)"
            @update:model-value="toggleChoice(f, c.value, $event)"
          >
            <span v-if="c.color" class="dot" :style="{ background: c.color }" />{{ c.label }}
          </AppCheckbox>
        </div>
        <DateTimePicker
          v-else-if="f.field === 'due'"
          :model-value="typeof f.value === 'string' ? f.value : ''"
          label="Fecha límite"
          placeholder="Fecha"
          @update:model-value="f.value = $event"
        />
        <SelectMenu
          v-else-if="fieldOf(f)?.kind === 'select'"
          :model-value="typeof f.value === 'string' || typeof f.value === 'number' ? f.value : null"
          :options="valueOptions(f)"
          :label="fieldOf(f)?.name ?? 'Valor'"
          @update:model-value="f.value = $event"
        />
        <SelectMenu
          v-else-if="fieldOf(f)?.kind === 'person'"
          :model-value="typeof f.value === 'number' ? f.value : null"
          :options="memberOptions"
          :label="fieldOf(f)?.name ?? 'Responsable'"
          @update:model-value="f.value = $event === null || $event === undefined ? undefined : Number($event)"
        />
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
