<script setup lang="ts">
// Selector de etiquetas con búsqueda: marca las existentes o crea una nueva si no existe.
import { computed, nextTick, ref, watch } from 'vue'
import { Check, ChevronDown, Plus, Search } from '@lucide/vue'
import { useFloatingMenu } from '@/composables/floatingMenu'
import { colorFor } from '@/lib/format'

const props = withDefaults(
  defineProps<{
    modelValue: string[]
    suggestions: string[]
    label: string
    variant?: 'field' | 'cell'
    placeholder?: string
  }>(),
  { variant: 'field', placeholder: 'Sin etiquetas' },
)
const emit = defineEmits<{ 'update:modelValue': [tags: string[]] }>()

const open = ref(false)
const query = ref('')
const trigger = ref<HTMLElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const search = ref<HTMLInputElement | null>(null)
const { style, place } = useFloatingMenu(open, trigger, panel, { minWidth: 250 })

/** Copia local para encadenar cambios rápidos sin esperar al guardado. */
const selected = ref<string[]>([...props.modelValue])
const extra = ref<string[]>([])
watch(
  () => props.modelValue,
  (v) => {
    selected.value = [...v]
  },
  { deep: true },
)

const allTags = computed(() => {
  const map = new Map<string, string>()
  for (const t of [...props.suggestions, ...extra.value]) {
    if (t && !map.has(t.toLowerCase())) map.set(t.toLowerCase(), t)
  }
  return [...map.values()].sort((a, b) => a.localeCompare(b, 'es'))
})
const filtered = computed(() => {
  const q = query.value.trim().toLowerCase()
  if (!q) return allTags.value
  return allTags.value.filter((t) => t.toLowerCase().includes(q))
})
const showCreate = computed(() => {
  const q = query.value.trim()
  return !!q && !allTags.value.some((t) => t.toLowerCase() === q.toLowerCase())
})
const shown = computed(() => (props.variant === 'cell' ? selected.value.slice(0, 2) : selected.value))
const more = computed(() => (props.variant === 'cell' ? Math.max(0, selected.value.length - 2) : 0))
const isSelected = (tag: string) => selected.value.some((t) => t.toLowerCase() === tag.toLowerCase())

function commit(tags: string[]) {
  selected.value = tags
  emit('update:modelValue', tags)
}
function addTag(raw: string) {
  const name = raw.trim()
  if (!name) return
  const existing = allTags.value.find((t) => t.toLowerCase() === name.toLowerCase())
  const value = existing ?? name
  if (isSelected(value)) return
  if (!existing) extra.value = [...extra.value, value]
  commit([...selected.value, value])
}
function toggleTag(tag: string) {
  if (isSelected(tag)) commit(selected.value.filter((t) => t.toLowerCase() !== tag.toLowerCase()))
  else addTag(tag)
  void nextTick(() => search.value?.focus())
}
function createCurrent() {
  const q = query.value.trim()
  if (!q) return
  addTag(q)
  query.value = ''
  void nextTick(() => search.value?.focus())
}
function onSearchKey(e: KeyboardEvent) {
  if (e.key === 'Enter') {
    e.preventDefault()
    if (query.value.trim()) createCurrent()
  } else if (e.key === 'Backspace' && !query.value && selected.value.length) {
    e.preventDefault()
    commit(selected.value.slice(0, -1))
  } else if (e.key === 'Tab') {
    close(false)
  }
}

async function show() {
  query.value = ''
  open.value = true
  await nextTick()
  place()
  search.value?.focus()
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
function onTriggerKey(e: KeyboardEvent) {
  if (e.key === 'ArrowDown') {
    e.preventDefault()
    if (!open.value) void show()
  }
}
</script>

<template>
  <div class="tags-picker" :class="[`variant-${variant}`, { open }]">
    <button
      ref="trigger"
      type="button"
      class="tags-trigger"
      :aria-label="label"
      aria-haspopup="listbox"
      :aria-expanded="open"
      @click="toggle"
      @keydown="onTriggerKey"
    >
      <span v-if="selected.length" class="tags-values">
        <span v-for="t in shown" :key="t" class="tag tag-chip" :style="{ '--c': colorFor(t) }">{{ t }}</span>
        <span v-if="more" class="tag-more">+{{ more }}</span>
      </span>
      <span v-else class="tags-placeholder">{{ placeholder }}</span>
      <ChevronDown :size="14" class="select-caret" />
    </button>

    <Teleport to="body">
      <div
        v-if="open"
        ref="panel"
        class="select-pop tags-pop"
        :style="style"
        role="listbox"
        aria-multiselectable="true"
        :aria-label="label"
      >
        <div class="select-search">
          <Search :size="14" />
          <input
            ref="search"
            v-model="query"
            type="text"
            placeholder="Buscar o crear etiqueta…"
            aria-label="Buscar o crear etiqueta"
            autocomplete="off"
            @keydown="onSearchKey"
          />
        </div>
        <div class="select-list">
          <button
            v-for="t in filtered"
            :key="t"
            type="button"
            class="select-option"
            :class="{ selected: isSelected(t) }"
            role="option"
            :aria-selected="isSelected(t)"
            :data-tag="t"
            @click="toggleTag(t)"
          >
            <span class="tag tag-chip" :style="{ '--c': colorFor(t) }">{{ t }}</span>
            <Check v-if="isSelected(t)" :size="14" class="select-check" />
          </button>
          <button
            v-if="showCreate"
            type="button"
            class="select-option create"
            role="option"
            :aria-selected="false"
            data-create
            @click="createCurrent"
          >
            <Plus :size="14" />
            <span>Crear «{{ query.trim() }}»</span>
          </button>
          <p v-if="!filtered.length && !showCreate" class="select-empty">Escribe para crear una etiqueta</p>
        </div>
      </div>
    </Teleport>
  </div>
</template>
