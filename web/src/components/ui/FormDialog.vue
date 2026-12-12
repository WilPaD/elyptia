<script setup lang="ts">
// Diálogo modal con un formulario propio (en el hueco por defecto).
import { nextTick, onMounted, ref } from 'vue'

withDefaults(defineProps<{ title: string; okLabel?: string; wide?: boolean }>(), { okLabel: 'Guardar', wide: false })
const emit = defineEmits<{ close: []; submit: [] }>()
const el = ref<HTMLDialogElement | null>(null)

onMounted(async () => {
  el.value?.showModal()
  await nextTick()
  el.value?.querySelector<HTMLElement>('input, select, textarea')?.focus()
})
</script>

<template>
  <dialog ref="el" class="form-dialog" :class="{ wide }" @cancel.prevent="emit('close')">
    <form @submit.prevent="emit('submit')">
      <h3>{{ title }}</h3>
      <slot />
      <div class="dlg-actions">
        <button type="button" class="ghost" @click="emit('close')">Cancelar</button>
        <button type="submit" class="primary">{{ okLabel }}</button>
      </div>
    </form>
  </dialog>
</template>
