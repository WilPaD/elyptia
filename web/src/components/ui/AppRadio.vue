<script setup lang="ts">
// Opción de grupo de radio propia, en fila normal o dentro de un menú.
const props = withDefaults(
  defineProps<{
    modelValue: string | number | boolean | null | undefined
    value: string | number | boolean
    label?: string
    disabled?: boolean
    variant?: 'default' | 'menu'
    size?: 'sm' | 'md'
  }>(),
  { variant: 'default', size: 'md', disabled: false },
)
const emit = defineEmits<{ 'update:modelValue': [value: string | number | boolean] }>()

function choose() {
  if (props.disabled || props.modelValue === props.value) return
  emit('update:modelValue', props.value)
}
</script>

<template>
  <button
    type="button"
    class="app-radio"
    :class="[`variant-${variant}`, `size-${size}`, { checked: modelValue === value, disabled }]"
    role="radio"
    :aria-checked="modelValue === value"
    :disabled="disabled"
    @click="choose"
  >
    <span class="app-radio-dot" aria-hidden="true" />
    <span v-if="label || $slots.default" class="app-radio-label"><slot>{{ label }}</slot></span>
  </button>
</template>
