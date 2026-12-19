<script setup lang="ts">
// Selector de fecha (y hora opcional) con calendario propio, acorde al diseño del sistema.
import { computed, nextTick, ref, watch } from 'vue'
import { Calendar, ChevronLeft, ChevronRight, Clock } from '@lucide/vue'
import { useFloatingMenu } from '@/composables/floatingMenu'

const props = withDefaults(
  defineProps<{
    modelValue: string | null | undefined
    label: string
    mode?: 'date' | 'datetime'
    variant?: 'field' | 'cell'
    placeholder?: string
    min?: string | null
    max?: string | null
    clearable?: boolean
    disabled?: boolean
  }>(),
  { mode: 'date', variant: 'field', clearable: true, disabled: false },
)
const emit = defineEmits<{ 'update:modelValue': [value: string] }>()

const WEEKDAYS = ['lun', 'mar', 'mié', 'jue', 'vie', 'sáb', 'dom']
const pad = (n: number) => String(n).padStart(2, '0')
const isoOf = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`
const todayIso = () => isoOf(new Date())
const parseIso = (s: string) => {
  const [y, m, d] = s.split('-').map(Number)
  return new Date(y ?? 1970, (m ?? 1) - 1, d ?? 1)
}
function normalizeTime(raw: string): string | null {
  const t = raw.trim()
  if (!t) return ''
  const m = /^(\d{1,2})(?::?(\d{2}))?$/.exec(t)
  if (!m) return null
  const h = Number(m[1])
  const min = Number(m[2] ?? '0')
  if (h < 0 || h > 23 || min < 0 || min > 59) return null
  return `${pad(h)}:${pad(min)}`
}

const open = ref(false)
const trigger = ref<HTMLElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const { style, place } = useFloatingMenu(open, trigger, panel, { minWidth: 306 })

const datePart = computed(() => (props.modelValue ? props.modelValue.split('T')[0] ?? '' : ''))
const timePart = computed(() => {
  const t = props.modelValue?.split('T')[1]
  return t ? t.slice(0, 5) : ''
})
const date = computed(() => (datePart.value ? parseIso(datePart.value) : null))

const display = computed(() => {
  const d = date.value
  if (!d) return ''
  const text = d.toLocaleDateString('es-ES', { day: 'numeric', month: 'short', year: 'numeric' })
  if (props.mode === 'datetime') return `${text}, ${timePart.value || '00:00'}`
  return text
})

const viewYear = ref(new Date().getFullYear())
const viewMonth = ref(new Date().getMonth())
const monthTitle = computed(() => {
  const s = new Date(viewYear.value, viewMonth.value, 1).toLocaleDateString('es-ES', { month: 'long', year: 'numeric' })
  return s.charAt(0).toUpperCase() + s.slice(1)
})
const timeText = ref(timePart.value || '09:00')

interface DayCell {
  iso: string
  day: number
  outside: boolean
  today: boolean
  selected: boolean
  disabled: boolean
}
const cells = computed<DayCell[]>(() => {
  const first = new Date(viewYear.value, viewMonth.value, 1)
  const offset = (first.getDay() + 6) % 7 // Lunes primero
  const start = new Date(viewYear.value, viewMonth.value, 1 - offset)
  const today = todayIso()
  const selected = datePart.value
  const min = props.min ? props.min.slice(0, 10) : ''
  const max = props.max ? props.max.slice(0, 10) : ''
  const out: DayCell[] = []
  for (let i = 0; i < 42; i++) {
    const d = new Date(start.getFullYear(), start.getMonth(), start.getDate() + i)
    const iso = isoOf(d)
    out.push({
      iso,
      day: d.getDate(),
      outside: d.getMonth() !== viewMonth.value,
      today: iso === today,
      selected: iso === selected,
      disabled: (!!min && iso < min) || (!!max && iso > max),
    })
  }
  return out
})

function dayLabel(iso: string): string {
  return parseIso(iso).toLocaleDateString('es-ES', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' })
}

async function show() {
  if (props.disabled) return
  const base = date.value ?? new Date()
  viewYear.value = base.getFullYear()
  viewMonth.value = base.getMonth()
  timeText.value = timePart.value || '09:00'
  open.value = true
  await nextTick()
  place()
  await nextTick()
  const focusIso = datePart.value || todayIso()
  const btn = panel.value?.querySelector<HTMLButtonElement>(`[data-day="${focusIso}"]`)
  ;(btn ?? panel.value)?.focus()
}
function close(refocus = true) {
  if (!open.value) return
  open.value = false
  if (refocus) trigger.value?.focus()
}
function toggle() {
  if (open.value) close()
  else void show()
}
function shiftMonth(delta: number) {
  const d = new Date(viewYear.value, viewMonth.value + delta, 1)
  viewYear.value = d.getFullYear()
  viewMonth.value = d.getMonth()
}
function chooseDay(iso: string) {
  if (props.mode === 'datetime') {
    const t = normalizeTime(timeText.value) || timePart.value || '09:00'
    timeText.value = t
    emit('update:modelValue', `${iso}T${t}`)
  } else {
    emit('update:modelValue', iso)
    close(true)
  }
}
function onTimeInput(e: Event) {
  timeText.value = (e.target as HTMLInputElement).value
  const n = normalizeTime(timeText.value)
  if (n && datePart.value) emit('update:modelValue', `${datePart.value}T${n}`)
}
function onTimeBlur() {
  const n = normalizeTime(timeText.value)
  const fixed = n || timePart.value || '09:00'
  timeText.value = fixed
  if (datePart.value) emit('update:modelValue', `${datePart.value}T${fixed}`)
}
function adjustTime(deltaMinutes: number) {
  const n = normalizeTime(timeText.value) || timePart.value || '09:00'
  const [h = 0, m = 0] = n.split(':').map(Number)
  const total = (h * 60 + m + deltaMinutes + 1440) % 1440
  timeText.value = `${pad(Math.floor(total / 60))}:${pad(total % 60)}`
  if (datePart.value) emit('update:modelValue', `${datePart.value}T${timeText.value}`)
}
function pickNow() {
  const now = new Date()
  if (props.mode === 'datetime') {
    emit('update:modelValue', `${isoOf(now)}T${pad(now.getHours())}:${pad(now.getMinutes())}`)
  } else {
    emit('update:modelValue', isoOf(now))
  }
  close(true)
}
function clear() {
  emit('update:modelValue', '')
  close(true)
}
function onDayKey(e: KeyboardEvent, iso: string) {
  let delta = 0
  if (e.key === 'ArrowLeft') delta = -1
  else if (e.key === 'ArrowRight') delta = 1
  else if (e.key === 'ArrowUp') delta = -7
  else if (e.key === 'ArrowDown') delta = 7
  else if (e.key === 'PageUp') delta = -30
  else if (e.key === 'PageDown') delta = 30
  else if (e.key === 'Escape') {
    e.preventDefault()
    e.stopPropagation()
    close(true)
    return
  } else return
  e.preventDefault()
  const d = parseIso(iso)
  d.setDate(d.getDate() + delta)
  const next = isoOf(d)
  viewYear.value = d.getFullYear()
  viewMonth.value = d.getMonth()
  void nextTick(() => panel.value?.querySelector<HTMLButtonElement>(`[data-day="${next}"]`)?.focus())
}
function onTriggerKey(e: KeyboardEvent) {
  if (e.key === 'ArrowDown') {
    e.preventDefault()
    if (!open.value) void show()
  }
}

watch(
  () => props.modelValue,
  (v) => {
    if (open.value) return
    const t = v?.split('T')[1]
    timeText.value = t ? t.slice(0, 5) : '09:00'
  },
)
</script>

<template>
  <div class="dt-picker" :class="[`variant-${variant}`, { open, disabled }]">
    <button
      ref="trigger"
      type="button"
      class="dt-trigger"
      :aria-label="label"
      aria-haspopup="dialog"
      :aria-expanded="open"
      :disabled="disabled"
      @click="toggle"
      @keydown="onTriggerKey"
    >
      <span class="dt-value" :class="{ empty: !display }">{{ display || placeholder || 'Elegir fecha' }}</span>
      <Calendar :size="14" class="dt-icon" />
    </button>

    <Teleport to="body">
      <div
        v-if="open"
        ref="panel"
        class="dt-pop"
        :style="style"
        role="dialog"
        :aria-label="label"
        tabindex="-1"
        @keydown.esc.stop.prevent="close(true)"
      >
        <div class="dt-head">
          <button type="button" class="dt-nav" aria-label="Mes anterior" @click="shiftMonth(-1)">
            <ChevronLeft :size="16" />
          </button>
          <div class="dt-title" aria-live="polite">{{ monthTitle }}</div>
          <button type="button" class="dt-nav" aria-label="Mes siguiente" @click="shiftMonth(1)">
            <ChevronRight :size="16" />
          </button>
        </div>
        <div class="dt-weekdays" aria-hidden="true">
          <span v-for="w in WEEKDAYS" :key="w">{{ w }}</span>
        </div>
        <div class="dt-grid">
          <button
            v-for="cell in cells"
            :key="cell.iso"
            type="button"
            class="dt-day"
            :class="{ outside: cell.outside, today: cell.today, selected: cell.selected }"
            :data-day="cell.iso"
            :disabled="cell.disabled"
            :aria-label="dayLabel(cell.iso)"
            :aria-pressed="cell.selected"
            :aria-current="cell.today ? 'date' : undefined"
            @click="chooseDay(cell.iso)"
            @keydown="onDayKey($event, cell.iso)"
          >
            {{ cell.day }}
          </button>
        </div>

        <div v-if="mode === 'datetime'" class="dt-time-row">
          <Clock :size="14" />
          <span class="dt-time-label">Hora</span>
          <input
            class="dt-time-input"
            type="text"
            inputmode="numeric"
            maxlength="5"
            :value="timeText"
            aria-label="Hora"
            placeholder="HH:MM"
            autocomplete="off"
            title="HH:MM (flechas ↑↓ para ajustar)"
            @input="onTimeInput"
            @blur="onTimeBlur"
            @focus="($event.target as HTMLInputElement).select()"
            @keydown.up.prevent="adjustTime(30)"
            @keydown.down.prevent="adjustTime(-30)"
            @keydown.enter.prevent="onTimeBlur()"
          />
        </div>

        <div class="dt-foot">
          <button type="button" class="dt-foot-btn" @click="pickNow">{{ mode === 'datetime' ? 'Ahora' : 'Hoy' }}</button>
          <button v-if="clearable" type="button" class="dt-foot-btn muted" :disabled="!modelValue" @click="clear">
            Borrar
          </button>
        </div>
      </div>
    </Teleport>
  </div>
</template>
