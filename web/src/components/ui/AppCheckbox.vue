<script setup lang="ts">
// Casilla propia reutilizable: casilla normal, chip o fila de menú.
import { Check } from '@lucide/vue'

const props = withDefaults(
  defineProps<{
    modelValue?: boolean
    label?: string
    disabled?: boolean
    variant?: 'default' | 'chip' | 'menu'
    size?: 'sm' | 'md'
  }>(),
  { modelValue: false, variant: 'default', size: 'md', disabled: false },
)
const emit = defineEmits<{
  'update:modelValue': [value: boolean]
  change: [value: boolean]
}>()

function toggle() {
  if (props.disabled) return
  const next = !props.modelValue
  emit('update:modelValue', next)
  emit('change', next)
}
</script>

<template>
  <button
    type="button"
    class="app-check"
    :class="[`variant-${variant}`, `size-${size}`, { checked: modelValue, disabled }]"
    role="checkbox"
    :aria-checked="modelValue"
    :disabled="disabled"
    @click="toggle"
  >
    <span class="app-check-box" aria-hidden="true"><Check :size="size === 'sm' ? 11 : 12" :stroke-width="3" /></span>
    <span v-if="label || $slots.default" class="app-check-label"><slot>{{ label }}</slot></span>
  </button>
</template>
