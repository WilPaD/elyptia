<script setup lang="ts">
// Desplegable propio, coherente con el tema claro/oscuro. Admite búsqueda y grupos.
import { computed, nextTick, ref, watch } from 'vue'
import { Check, ChevronDown, Search } from '@lucide/vue'
import { useFloatingMenu } from '@/composables/floatingMenu'
import type { SelectOption } from './select'

const props = withDefaults(
  defineProps<{
    modelValue: string | number | null | undefined
    options: SelectOption[]
    label: string
    placeholder?: string
    variant?: 'field' | 'inline' | 'cell' | 'status'
    searchable?: boolean
    disabled?: boolean
    menuWidth?: number
  }>(),
  { placeholder: '—', variant: 'field', searchable: false, disabled: false },
)
const emit = defineEmits<{ 'update:modelValue': [value: string | number | null | undefined] }>()

const open = ref(false)
const teleportTo = ref<HTMLElement | string>('body')
const query = ref('')
const highlight = ref(0)
const trigger = ref<HTMLElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const search = ref<HTMLInputElement | null>(null)
const { style, place } = useFloatingMenu(open, trigger, panel, { minWidth: props.menuWidth ?? 210 })

const current = computed(() => props.options.find((o) => String(o.value) === String(props.modelValue)))
const filtered = computed(() => {
  const q = query.value.trim().toLowerCase()
  if (!q) return props.options
  return props.options.filter((o) => o.label.toLowerCase().includes(q) || (o.group ?? '').toLowerCase().includes(q))
})

watch(filtered, () => {
  if (highlight.value >= filtered.value.length) highlight.value = Math.max(0, filtered.value.length - 1)
  if (open.value) void nextTick().then(place)
})

async function show() {
  if (props.disabled) return
  // Dentro de un <dialog> nativo (top layer) el menú debe vivir ahí para quedar por encima.
  teleportTo.value = trigger.value?.closest('dialog') ?? 'body'
  query.value = ''
  open.value = true
  const selected = filtered.value.findIndex((o) => String(o.value) === String(props.modelValue))
  highlight.value = selected >= 0 ? selected : 0
  await nextTick()
  place()
  if (props.searchable) {
    search.value?.focus()
    search.value?.select()
  } else {
    panel.value?.focus()
  }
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
function optionKey(o: SelectOption): string {
  return `${typeof o.value}:${String(o.value)}`
}
function choose(o: SelectOption) {
  if (o.disabled) return
  if (String(o.value) !== String(props.modelValue)) emit('update:modelValue', o.value)
  close()
}
function move(delta: number) {
  const n = filtered.value.length
  if (!n) return
  highlight.value = (highlight.value + delta + n) % n
  void nextTick(() => panel.value?.querySelector('.select-option.highlight')?.scrollIntoView({ block: 'nearest' }))
}
function onTriggerKey(e: KeyboardEvent) {
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault()
    if (!open.value) void show()
  }
}
function onPanelKey(e: KeyboardEvent) {
  if (!open.value) return
  if (e.key === 'ArrowDown') {
    e.preventDefault()
    move(1)
  } else if (e.key === 'ArrowUp') {
    e.preventDefault()
    move(-1)
  } else if (e.key === 'Home') {
    e.preventDefault()
    highlight.value = 0
  } else if (e.key === 'End') {
    e.preventDefault()
    highlight.value = Math.max(0, filtered.value.length - 1)
  } else if (e.key === 'Enter') {
    e.preventDefault()
    const o = filtered.value[highlight.value]
    if (o) choose(o)
  } else if (e.key === 'Tab') {
    close(false)
  }
}
</script>

<template>
  <div class="select-menu" :class="[`variant-${variant}`, { open, disabled }]">
    <button
      ref="trigger"
      type="button"
      class="select-trigger"
      :style="variant === 'status' ? { '--c': current?.color ?? 'var(--faint)' } : undefined"
      :aria-label="label"
      aria-haspopup="listbox"
      :aria-expanded="open"
      :disabled="disabled"
      @click="toggle"
      @keydown="onTriggerKey"
    >
      <span class="select-value">
        <component
          :is="current.icon"
          v-if="current?.icon"
          :size="13"
          class="select-ico"
          :style="{ color: current.color }"
        />
        <span v-else-if="current?.color" class="select-dot" :style="{ background: current.color }" />
        <span class="select-label">{{ current?.triggerLabel ?? current?.label ?? placeholder }}</span>
      </span>
      <ChevronDown :size="14" class="select-caret" />
    </button>

    <Teleport :to="teleportTo">
      <div
        v-if="open"
        ref="panel"
        class="select-pop"
        :style="style"
        role="listbox"
        :aria-label="label"
        tabindex="-1"
        @keydown="onPanelKey"
      >
        <div v-if="searchable" class="select-search">
          <Search :size="14" />
          <input
            ref="search"
            v-model="query"
            type="text"
            placeholder="Buscar…"
            :aria-label="`Buscar ${label.toLowerCase()}`"
            autocomplete="off"
          />
        </div>
        <div class="select-list">
          <template v-for="(o, i) in filtered" :key="optionKey(o)">
            <div v-if="o.group && (i === 0 || filtered[i - 1]?.group !== o.group)" class="select-group-label">
              {{ o.group }}
            </div>
            <button
              type="button"
              class="select-option"
              :class="{
                selected: String(o.value) === String(modelValue),
                highlight: i === highlight,
                disabled: o.disabled,
              }"
              role="option"
              :aria-selected="String(o.value) === String(modelValue)"
              :data-value="String(o.value)"
              :disabled="o.disabled"
              @mouseenter="highlight = i"
              @click="choose(o)"
            >
              <component :is="o.icon" v-if="o.icon" :size="14" class="select-ico" :style="{ color: o.color }" />
              <span v-else-if="o.color" class="select-dot" :style="{ background: o.color }" />
              <span class="select-option-text">
                <span class="select-option-label">{{ o.label }}</span>
                <span v-if="o.hint" class="select-option-hint">{{ o.hint }}</span>
              </span>
              <Check v-if="String(o.value) === String(modelValue)" :size="14" class="select-check" />
            </button>
          </template>
          <p v-if="!filtered.length" class="select-empty">Sin resultados</p>
        </div>
      </div>
    </Teleport>
  </div>
</template>
