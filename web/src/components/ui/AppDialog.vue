<script setup lang="ts">
import { nextTick, ref, watch } from 'vue'
import { closeDialog, dialogState } from '@/composables/dialog'

const el = ref<HTMLDialogElement | null>(null)
const input = ref<HTMLInputElement | null>(null)
const ok = ref<HTMLButtonElement | null>(null)
const text = ref('')

watch(
  () => dialogState.open,
  async (open) => {
    if (!el.value) return
    if (open) {
      text.value = dialogState.value ?? ''
      if (!el.value.open) el.value.showModal()
      await nextTick()
      if (dialogState.value !== null) {
        input.value?.focus()
        input.value?.select()
      } else ok.value?.focus()
    } else if (el.value.open) {
      el.value.close()
    }
  },
)

function submit(accepted: boolean) {
  closeDialog(accepted, text.value)
}
</script>

<template>
  <dialog ref="el" @cancel.prevent="submit(false)">
    <form @submit.prevent="submit(true)">
      <h3>{{ dialogState.title }}</h3>
      <p v-if="dialogState.message">{{ dialogState.message }}</p>
      <input v-if="dialogState.value !== null" ref="input" v-model="text" class="dlg-input" autocomplete="off" />
      <div class="dlg-actions">
        <button type="button" class="ghost" @click="submit(false)">Cancelar</button>
        <button ref="ok" type="submit" class="primary" :class="{ danger: dialogState.danger }">
          {{ dialogState.okLabel }}
        </button>
      </div>
    </form>
  </dialog>
</template>
