import { defineStore } from 'pinia'
import { ref, watch } from 'vue'

export type Theme = 'light' | 'dark'
export type ViewKind = 'list' | 'board'

function load<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key)
    return raw === null ? fallback : (JSON.parse(raw) as T)
  } catch {
    return fallback
  }
}

/** Preferencias de este dispositivo (se guardan en localStorage). */
export const usePrefs = defineStore('prefs', () => {
  // El tema se guarda como texto plano: index.html lo lee antes de cargar la app.
  const theme = ref<Theme>(localStorage.getItem('orbita.theme') === 'dark' ? 'dark' : 'light')
  const view = ref<ViewKind>(load<ViewKind>('orbita.view', 'list'))
  const showClosed = ref(load('orbita.showClosed', true))
  const collapsedSpaces = ref<number[]>(load('orbita.collapsedSpaces', []))
  const lastListId = ref<number | null>(load('orbita.lastList', null))

  watch(
    theme,
    (t) => {
      localStorage.setItem('orbita.theme', t)
      document.documentElement.dataset.theme = t
    },
    { immediate: true },
  )
  watch(view, (v) => localStorage.setItem('orbita.view', JSON.stringify(v)))
  watch(showClosed, (v) => localStorage.setItem('orbita.showClosed', JSON.stringify(v)))
  watch(collapsedSpaces, (v) => localStorage.setItem('orbita.collapsedSpaces', JSON.stringify(v)), {
    deep: true,
  })
  watch(lastListId, (v) => localStorage.setItem('orbita.lastList', JSON.stringify(v)))

  function toggleTheme() {
    theme.value = theme.value === 'dark' ? 'light' : 'dark'
  }

  function toggleSpace(id: number) {
    const i = collapsedSpaces.value.indexOf(id)
    if (i >= 0) collapsedSpaces.value.splice(i, 1)
    else collapsedSpaces.value.push(id)
  }

  function expandSpace(id: number) {
    const i = collapsedSpaces.value.indexOf(id)
    if (i >= 0) collapsedSpaces.value.splice(i, 1)
  }

  return {
    theme,
    view,
    showClosed,
    collapsedSpaces,
    lastListId,
    toggleTheme,
    toggleSpace,
    expandSpace,
  }
})
