<script setup lang="ts">
// Botón "+ Añadir tarea" que se convierte en un campo de texto. Enter crea y deja el campo abierto.
import { nextTick, ref } from 'vue'
import { Plus } from '@lucide/vue'

const emit = defineEmits<{ submit: [title: string] }>()
defineExpose({ open })

const editing = ref(false)
const text = ref('')
const input = ref<HTMLInputElement | null>(null)

async function open() {
  editing.value = true
  await nextTick()
  input.value?.focus()
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    text.value = ''
    editing.value = false
  } else if (e.key === 'Enter' && text.value.trim()) {
    emit('submit', text.value.trim())
    text.value = ''
  }
}

function onBlur() {
  if (!text.value.trim()) editing.value = false
}
</script>

<template>
  <input
    v-if="editing"
    ref="input"
    v-model="text"
    class="quick-input"
    placeholder="Nombre de la tarea (Enter para guardar, Esc para cancelar)"
    @keydown="onKey"
    @blur="onBlur"
  />
  <button v-else type="button" class="add-inline" @click="open"><Plus :size="14" />Añadir tarea</button>
</template>
