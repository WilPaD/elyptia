import { ref } from 'vue'

/** Paleta de comandos (Ctrl/⌘ K). */
export const paletteOpen = ref(false)
export const paletteInitial = ref('')

export function openPalette(text = '') {
  paletteInitial.value = text
  paletteOpen.value = true
}

export function closePalette() {
  paletteOpen.value = false
}
