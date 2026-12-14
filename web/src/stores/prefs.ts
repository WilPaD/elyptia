import { defineStore } from 'pinia'
import { ref, watch } from 'vue'
import type { ViewKind } from '@/lib/types'

export type { ViewKind }
export type Theme = 'light' | 'dark'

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
  const theme = ref<Theme>(localStorage.getItem('elyptia.theme') === 'dark' ? 'dark' : 'light')
  const view = ref<ViewKind>(load<ViewKind>('elyptia.view', 'list'))
  const showClosed = ref(load('elyptia.showClosed', true))
  const collapsedSpaces = ref<number[]>(load('elyptia.collapsedSpaces', []))
  const collapsedFolders = ref<number[]>(load('elyptia.collapsedFolders', []))
  const lastListId = ref<number | null>(load('elyptia.lastList', null))

  watch(
    theme,
    (t) => {
      localStorage.setItem('elyptia.theme', t)
      document.documentElement.dataset.theme = t
    },
    { immediate: true },
  )
  watch(view, (v) => localStorage.setItem('elyptia.view', JSON.stringify(v)))
  watch(showClosed, (v) => localStorage.setItem('elyptia.showClosed', JSON.stringify(v)))
  watch(collapsedSpaces, (v) => localStorage.setItem('elyptia.collapsedSpaces', JSON.stringify(v)), {
    deep: true,
  })
  watch(collapsedFolders, (v) => localStorage.setItem('elyptia.collapsedFolders', JSON.stringify(v)), {
    deep: true,
  })
  watch(lastListId, (v) => localStorage.setItem('elyptia.lastList', JSON.stringify(v)))

  function toggleTheme() {
    theme.value = theme.value === 'dark' ? 'light' : 'dark'
  }

  function toggleSpace(id: number) {
    const i = collapsedSpaces.value.indexOf(id)
    if (i >= 0) collapsedSpaces.value.splice(i, 1)
    else collapsedSpaces.value.push(id)
  }

  function toggleFolder(id: number) {
    const i = collapsedFolders.value.indexOf(id)
    if (i >= 0) collapsedFolders.value.splice(i, 1)
    else collapsedFolders.value.push(id)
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
    collapsedFolders,
    lastListId,
    toggleTheme,
    toggleSpace,
    toggleFolder,
    expandSpace,
  }
})
