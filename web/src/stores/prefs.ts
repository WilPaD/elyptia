import { defineStore } from 'pinia'
import { computed, ref, watch } from 'vue'
import type { ViewKind } from '@/lib/types'

export type { ViewKind }

/** Temas disponibles: dos clásicos (claro/oscuro) y dos identidades más. */
export const THEMES = [
  { id: 'light', label: 'Claro', dark: false, swatches: ['#edf2ed', '#fcfdfb', '#0e756c'] },
  { id: 'dark', label: 'Oscuro', dark: true, swatches: ['#0b1513', '#12211d', '#64d7bf'] },
  { id: 'ocaso', label: 'Ocaso', dark: true, swatches: ['#151019', '#211826', '#ff9e8a'] },
  { id: 'marea', label: 'Marea', dark: false, swatches: ['#edf4f7', '#fbfdfe', '#0b6b8f'] },
] as const
export type Theme = (typeof THEMES)[number]['id']
const THEME_IDS = THEMES.map((t) => t.id) as Theme[]
function savedTheme(): Theme {
  const raw = localStorage.getItem('elyptia.theme')
  return raw && (THEME_IDS as string[]).includes(raw) ? (raw as Theme) : 'light'
}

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
  const theme = ref<Theme>(savedTheme())
  const isDark = computed(() => THEMES.find((t) => t.id === theme.value)?.dark ?? false)
  const themeInfo = computed(() => THEMES.find((t) => t.id === theme.value) ?? THEMES[0])
  const view = ref<ViewKind>(load<ViewKind>('elyptia.view', 'list'))
  const showClosed = ref(load('elyptia.showClosed', true))
  const collapsedSpaces = ref<number[]>(load('elyptia.collapsedSpaces', []))
  const collapsedFolders = ref<number[]>(load('elyptia.collapsedFolders', []))
  /** Listas con sus tareas desplegadas en la barra lateral (por defecto, plegadas). */
  const expandedLists = ref<number[]>(load('elyptia.expandedLists', []))
  const lastListId = ref<number | null>(load('elyptia.lastList', null))

  watch(
    theme,
    (t) => {
      localStorage.setItem('elyptia.theme', t)
      document.documentElement.dataset.theme = t
      const color = t === 'light' ? '#edf2ed' : t === 'marea' ? '#edf4f7' : t === 'ocaso' ? '#151019' : '#0b1513'
      document.querySelectorAll('meta[name="theme-color"]').forEach((m) => m.setAttribute('content', color))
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
  watch(expandedLists, (v) => localStorage.setItem('elyptia.expandedLists', JSON.stringify(v)), { deep: true })
  watch(lastListId, (v) => localStorage.setItem('elyptia.lastList', JSON.stringify(v)))

  function setTheme(t: Theme) {
    theme.value = t
  }

  /** Recorre los temas en orden (atajo de la paleta y del menú contextual). */
  function toggleTheme() {
    const i = THEMES.findIndex((t) => t.id === theme.value)
    theme.value = THEMES[(i + 1) % THEMES.length]!.id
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

  function toggleList(id: number) {
    const i = expandedLists.value.indexOf(id)
    if (i >= 0) expandedLists.value.splice(i, 1)
    else expandedLists.value.push(id)
  }

  function expandSpace(id: number) {
    const i = collapsedSpaces.value.indexOf(id)
    if (i >= 0) collapsedSpaces.value.splice(i, 1)
  }

  return {
    theme,
    isDark,
    themeInfo,
    view,
    showClosed,
    collapsedSpaces,
    collapsedFolders,
    expandedLists,
    lastListId,
    setTheme,
    toggleTheme,
    toggleSpace,
    toggleFolder,
    toggleList,
    expandSpace,
  }
})
