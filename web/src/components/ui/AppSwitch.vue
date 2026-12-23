<script setup lang="ts">
// Interruptor propio accesible (role="switch") para activar y pausar ajustes.
const props = withDefaults(
  defineProps<{
    modelValue?: boolean
    label?: string
    disabled?: boolean
    title?: string
  }>(),
  { modelValue: false, disabled: false },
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
    class="app-switch"
    :class="{ on: modelValue, disabled }"
    role="switch"
    :aria-checked="modelValue"
    :disabled="disabled"
    :title="title"
    @click="toggle"
  >
    <span class="app-switch-track" aria-hidden="true"><span class="app-switch-thumb" /></span>
    <span v-if="label || $slots.default" class="app-switch-label"><slot>{{ label }}</slot></span>
  </button>
</template>
