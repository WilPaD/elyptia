<script setup lang="ts">
// Campo de hora HH:MM con estilo del sistema (sin el selector nativo del navegador).
import { ref, watch } from 'vue'
import { Clock } from '@lucide/vue'

const props = withDefaults(defineProps<{ modelValue: string | null | undefined; label: string; disabled?: boolean }>(), {
  disabled: false,
})
const emit = defineEmits<{ 'update:modelValue': [value: string] }>()

const pad = (n: number) => String(n).padStart(2, '0')
function normalize(raw: string): string | null {
  const t = raw.trim()
  if (!t) return ''
  const m = /^(\d{1,2})(?::?(\d{2}))?$/.exec(t)
  if (!m) return null
  const h = Number(m[1])
  const min = Number(m[2] ?? '0')
  if (h < 0 || h > 23 || min < 0 || min > 59) return null
  return `${pad(h)}:${pad(min)}`
}

const input = ref<HTMLInputElement | null>(null)
const text = ref(props.modelValue ?? '')
watch(
  () => props.modelValue,
  (v) => {
    if (document.activeElement !== input.value) text.value = v ?? ''
  },
)

function onInput(e: Event) {
  const raw = (e.target as HTMLInputElement).value
  text.value = raw
  if (!raw.trim()) {
    emit('update:modelValue', '')
    return
  }
  const n = normalize(raw)
  if (n) emit('update:modelValue', n)
}
function onBlur() {
  const n = normalize(text.value)
  if (!n) {
    const restore = props.modelValue ?? ''
    text.value = restore
    return
  }
  text.value = n
  if (n !== props.modelValue) emit('update:modelValue', n)
}
function adjust(deltaMinutes: number) {
  const n = normalize(text.value) || props.modelValue || '09:00'
  const [h = 0, m = 0] = n.split(':').map(Number)
  const total = (h * 60 + m + deltaMinutes + 1440) % 1440
  text.value = `${pad(Math.floor(total / 60))}:${pad(total % 60)}`
  emit('update:modelValue', text.value)
}
</script>

<template>
  <span class="time-field">
    <Clock :size="14" class="time-ico" />
    <input
      ref="input"
      type="text"
      inputmode="numeric"
      maxlength="5"
      :value="text"
      :aria-label="label"
      :disabled="disabled"
      placeholder="HH:MM"
      autocomplete="off"
      title="HH:MM (flechas ↑↓ para ajustar)"
      @input="onInput"
      @blur="onBlur"
      @focus="($event.target as HTMLInputElement).select()"
      @keydown.up.prevent="adjust(30)"
      @keydown.down.prevent="adjust(-30)"
      @keydown.enter.prevent="($event.target as HTMLInputElement).blur()"
    />
  </span>
</template>
