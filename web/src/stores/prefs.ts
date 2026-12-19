import { defineStore } from 'pinia'
import { computed, ref, watch } from 'vue'
import type { ViewKind } from '@/lib/types'

export type { ViewKind }

/** Familias de tema. Cada una tiene versión clara y oscura. */
export const THEMES = [
  { id: 'default', label: 'Default', light: 'default-light', dark: 'default-dark', swatches: { light: ['#ffffff', '#f8f9fb', '#6d5dfc', '#e7e9ed'], dark: ['#1e1f22', '#18191b', '#8576ff', '#33353a'] } },
  { id: 'elyptia', label: 'Elyptia', light: 'light', dark: 'dark', swatches: { light: ['#f2f4f9', '#e5e8f2', '#4b3fa0', '#cfd5e5'], dark: ['#0d0b1c', '#15112f', '#5fd9ee', '#30295b'] } },
  { id: 'menta', label: 'Menta', light: 'menta-light', dark: 'menta-dark', swatches: { light: ['#edf2ed', '#e3ece6', '#0e756c', '#cfdcd4'], dark: ['#0b1513', '#0f2a25', '#64d7bf', '#263d35'] } },
  { id: 'ocaso', label: 'Ocaso', light: 'ocaso-light', dark: 'ocaso-dark', swatches: { light: ['#f8efec', '#f1e3de', '#b5413f', '#e2cfc9'], dark: ['#151019', '#1a1221', '#ff9e8a', '#3b2b45'] } },
  { id: 'marea', label: 'Marea', light: 'marea-light', dark: 'marea-dark', swatches: { light: ['#edf4f7', '#e1edf3', '#0b6b8f', '#c6d9e2'], dark: ['#081820', '#0f2a36', '#5fd0e8', '#1d3a47'] } },
  { id: 'cerezo', label: 'Cerezo', light: 'cerezo-light', dark: 'cerezo-dark', swatches: { light: ['#f8eef2', '#f1e1e8', '#a82d58', '#e2ccd6'], dark: ['#170d13', '#1e111a', '#ff8fb3', '#432838'] } },
  { id: 'bosque', label: 'Bosque', light: 'bosque-light', dark: 'bosque-dark', swatches: { light: ['#f2f2e7', '#e8e9d9', '#4f6b2f', '#d5d8c2'], dark: ['#10150c', '#141c10', '#b2d97a', '#34432a'] } },
  { id: 'pizarra', label: 'Pizarra', light: 'pizarra-light', dark: 'pizarra-dark', swatches: { light: ['#eef0f2', '#e2e5e9', '#34506b', '#cbd1d8'], dark: ['#12161b', '#171d24', '#9dc3e6', '#37424e'] } },
  { id: 'ambar', label: 'Ámbar', light: 'ambar-light', dark: 'ambar-dark', swatches: { light: ['#f7f1e6', '#eee4d2', '#9a5a12', '#ddcfb8'], dark: ['#14100a', '#1b150d', '#f2b35e', '#433626'] } },
] as const

export type PaletteId = (typeof THEMES)[number]['id']
export type ThemeMode = 'light' | 'dark'
export type Theme = (typeof THEMES)[number]['light'] | (typeof THEMES)[number]['dark']

function variantOf(palette: PaletteId, mode: ThemeMode): Theme {
  const info = THEMES.find((t) => t.id === palette) ?? THEMES[0]
  return (mode === 'dark' ? info.dark : info.light) as Theme
}

/** Acepta también ids antiguos (`ocaso`, `marea`, `cobalto-*`) guardados en versiones anteriores. */
function parseVariant(raw: string | null | undefined): { palette: PaletteId; mode: ThemeMode } | null {
  if (!raw) return null
  if (raw === 'ocaso') return { palette: 'ocaso', mode: 'dark' }
  if (raw === 'marea') return { palette: 'marea', mode: 'light' }
  if (raw === 'cobalto-light') return { palette: 'elyptia', mode: 'light' }
  if (raw === 'cobalto-dark') return { palette: 'elyptia', mode: 'dark' }
  for (const t of THEMES) {
    if (raw === t.light) return { palette: t.id, mode: 'light' }
    if (raw === t.dark) return { palette: t.id, mode: 'dark' }
  }
  return null
}

function initialVariant(): { palette: PaletteId; mode: ThemeMode } {
  const raw = localStorage.getItem('elyptia.theme') ?? localStorage.getItem('orbita.theme')
  return parseVariant(raw) ?? { palette: 'elyptia', mode: 'light' }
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
  const first = initialVariant()
  const theme = ref<Theme>(variantOf(first.palette, first.mode))
  const palette = computed<PaletteId>(() => parseVariant(theme.value)?.palette ?? 'elyptia')
  const mode = computed<ThemeMode>(() => parseVariant(theme.value)?.mode ?? 'light')
  const paletteInfo = computed(() => THEMES.find((t) => t.id === palette.value) ?? THEMES[0])
  const isDark = computed(() => mode.value === 'dark')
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
      const v = parseVariant(t) ?? { palette: 'elyptia' as const, mode: 'light' as const }
      const info = THEMES.find((p) => p.id === v.palette) ?? THEMES[0]
      const color = info.swatches[v.mode][0]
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

  function setTheme(p: PaletteId, m: ThemeMode) {
    theme.value = variantOf(p, m)
  }
  function setPalette(p: PaletteId) {
    setTheme(p, mode.value)
  }
  function setMode(m: ThemeMode) {
    setTheme(palette.value, m)
  }
  /** Recorre las familias de tema manteniendo el modo actual. */
  function cyclePalette() {
    const i = THEMES.findIndex((t) => t.id === palette.value)
    setPalette(THEMES[(i + 1) % THEMES.length]!.id)
  }
  function toggleMode() {
    setMode(mode.value === 'dark' ? 'light' : 'dark')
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
    mode,
    palette,
    paletteInfo,
    isDark,
    view,
    showClosed,
    collapsedSpaces,
    collapsedFolders,
    expandedLists,
    lastListId,
    setTheme,
    setPalette,
    setMode,
    cyclePalette,
    toggleMode,
    toggleSpace,
    toggleFolder,
    toggleList,
    expandSpace,
  }
})
