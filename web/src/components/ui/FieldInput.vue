<script setup lang="ts">
// Editor del valor de un campo personalizado según su tipo. Emite `null` para borrarlo.
import { computed } from 'vue'
import { ExternalLink } from '@lucide/vue'
import type { CustomField, Member } from '@/lib/types'
import AppCheckbox from './AppCheckbox.vue'
import DateTimePicker from './DateTimePicker.vue'
import SelectMenu from './SelectMenu.vue'
import type { SelectOption } from './select'

const props = withDefaults(defineProps<{ field: CustomField; value: unknown; members: Member[]; variant?: 'field' | 'cell' }>(), {
  variant: 'field',
})
const emit = defineEmits<{ change: [value: unknown] }>()

function onInput(e: Event) {
  const el = e.target as HTMLInputElement | HTMLSelectElement
  const raw = el.value
  switch (props.field.kind) {
    case 'number':
      emit('change', raw === '' ? null : Number(raw))
      break
    case 'person':
      emit('change', raw === '' ? null : Number(raw))
      break
    case 'relation': {
      const ids = raw
        .split(/[,\s]+/)
        .map((x) => Number(x.replace('#', '')))
        .filter((n) => Number.isInteger(n) && n !== 0)
      emit('change', ids.length ? ids : null)
      break
    }
    default:
      emit('change', raw.trim() === '' ? null : raw.trim())
  }
}

const selectOptions = computed<SelectOption[]>(() => {
  const empty: SelectOption = { value: '', label: '—' }
  if (props.field.kind === 'select') {
    return [empty, ...props.field.options.map((o) => ({ value: o.id, label: o.name, color: o.color ?? undefined }))]
  }
  return [empty, ...props.members.map((m) => ({ value: m.id, label: m.name }))]
})
const selectedValue = computed(() =>
  props.value === null || props.value === undefined ? '' : (props.value as string | number),
)
function onSelect(v: string | number | null | undefined) {
  if (v === '') emit('change', null)
  else emit('change', typeof v === 'number' ? v : Number(v))
}

function relationText(v: unknown): string {
  return Array.isArray(v) ? v.map((x) => `#${x}`).join(', ') : ''
}
</script>

<template>
  <span class="field-input">
    <SelectMenu
      v-if="field.kind === 'select' || field.kind === 'person'"
      :model-value="selectedValue"
      :options="selectOptions"
      :label="field.name"
      :variant="variant"
      @update:model-value="onSelect"
    />
    <AppCheckbox
      v-else-if="field.kind === 'checkbox'"
      :model-value="value === true"
      :aria-label="field.name"
      :size="variant === 'cell' ? 'sm' : 'md'"
      @update:model-value="emit('change', $event ? true : null)"
    />
    <DateTimePicker
      v-else-if="field.kind === 'date'"
      :model-value="typeof value === 'string' ? value : ''"
      :label="field.name"
      :variant="variant"
      placeholder="—"
      @update:model-value="emit('change', $event || null)"
    />
    <input v-else-if="field.kind === 'number'" type="number" step="any" :value="value ?? ''" placeholder="—" @change="onInput" />
    <input
      v-else-if="field.kind === 'relation'"
      :value="relationText(value)"
      placeholder="#12, #15"
      title="Ids de tareas del mismo espacio"
      @change="onInput"
    />
    <template v-else-if="field.kind === 'url'">
      <input type="url" :value="value ?? ''" placeholder="https://…" @change="onInput" />
      <a v-if="value" :href="String(value)" target="_blank" rel="noopener" class="icon-btn" title="Abrir" @click.stop>
        <ExternalLink :size="13" />
      </a>
    </template>
    <input v-else :value="value ?? ''" placeholder="—" @change="onInput" />
  </span>
</template>
