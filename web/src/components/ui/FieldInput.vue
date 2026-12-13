<script setup lang="ts">
// Editor del valor de un campo personalizado según su tipo. Emite `null` para borrarlo.
import { ExternalLink } from '@lucide/vue'
import type { CustomField, Member } from '@/lib/types'

const props = defineProps<{ field: CustomField; value: unknown; members: Member[] }>()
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

function relationText(v: unknown): string {
  return Array.isArray(v) ? v.map((x) => `#${x}`).join(', ') : ''
}

function optionColor(v: unknown): string | undefined {
  return props.field.options.find((o) => o.id === v)?.color ?? undefined
}
</script>

<template>
  <span class="field-input">
    <select
      v-if="field.kind === 'select'"
      :value="value ?? ''"
      :style="optionColor(value) ? { color: optionColor(value) } : {}"
      @change="onInput"
    >
      <option value="">—</option>
      <option v-for="o in field.options" :key="o.id" :value="o.id">{{ o.name }}</option>
    </select>
    <input
      v-else-if="field.kind === 'checkbox'"
      type="checkbox"
      :checked="value === true"
      @change="emit('change', ($event.target as HTMLInputElement).checked ? true : null)"
    />
    <select v-else-if="field.kind === 'person'" :value="value ?? ''" @change="onInput">
      <option value="">—</option>
      <option v-for="m in members" :key="m.id" :value="m.id">{{ m.name }}</option>
    </select>
    <input v-else-if="field.kind === 'date'" type="date" :value="value ?? ''" @change="onInput" />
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
