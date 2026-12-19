<script setup lang="ts">
// Marco propio de la app de escritorio: controles de ventana, zona de arrastre y bordes
// redimensionables. En el navegador no se muestra nada.
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useRoute } from 'vue-router'
import { Copy, Minus, Square, X } from '@lucide/vue'
import { mainDesktopWindow } from '@/lib/desktop'

const route = useRoute()
const win = mainDesktopWindow()
const maximized = ref(false)
let resizeTimer: ReturnType<typeof setTimeout> | undefined

const onAuth = computed(() => ['login', 'setup', 'invite'].includes(String(route.name)))

const RESIZERS = [
  { dir: 'North', cls: 'n' },
  { dir: 'South', cls: 's' },
  { dir: 'West', cls: 'w' },
  { dir: 'East', cls: 'e' },
  { dir: 'NorthWest', cls: 'nw' },
  { dir: 'NorthEast', cls: 'ne' },
  { dir: 'SouthWest', cls: 'sw' },
  { dir: 'SouthEast', cls: 'se' },
] as const

async function syncMaximized() {
  if (!win) return
  try {
    maximized.value = await win.isMaximized()
    document.documentElement.classList.toggle('is-maximized', maximized.value)
  } catch {
    // Si no hay permiso o la ventana aún no está lista, se conserva el estado actual.
  }
}

function onResize() {
  clearTimeout(resizeTimer)
  resizeTimer = setTimeout(() => void syncMaximized(), 80)
}

function minimize() {
  void win?.minimize().catch(() => {})
}

async function toggleMaximize() {
  if (!win) return
  try {
    await win.toggleMaximize()
    await syncMaximized()
  } catch {
    // Sin cambios si el sistema no permite maximizar.
  }
}

function close() {
  void win?.close().catch(() => {})
}

function startResize(e: PointerEvent, direction: string) {
  if (e.button !== 0) return
  e.preventDefault()
  void win?.startResizeDragging(direction).catch(() => {})
}

onMounted(() => {
  if (!win) return
  document.documentElement.classList.add('is-desktop')
  void syncMaximized()
  window.addEventListener('resize', onResize)
})

onBeforeUnmount(() => {
  clearTimeout(resizeTimer)
  window.removeEventListener('resize', onResize)
  document.documentElement.classList.remove('is-desktop')
})
</script>

<template>
  <div v-if="win" class="window-chrome" :class="{ 'on-auth': onAuth }">
    <span
      v-for="r in RESIZERS"
      :key="r.dir"
      class="window-resize"
      :class="`r-${r.cls}`"
      aria-hidden="true"
      @pointerdown="startResize($event, r.dir)"
    />
    <div class="window-controls" role="group" aria-label="Controles de ventana">
      <button type="button" class="window-btn" title="Minimizar" aria-label="Minimizar" @click="minimize">
        <Minus :size="14" />
      </button>
      <button
        type="button"
        class="window-btn"
        :title="maximized ? 'Restaurar' : 'Maximizar'"
        :aria-label="maximized ? 'Restaurar' : 'Maximizar'"
        @click="toggleMaximize"
      >
        <Copy v-if="maximized" :size="12" />
        <Square v-else :size="11" />
      </button>
      <button type="button" class="window-btn close" title="Cerrar" aria-label="Cerrar" @click="close">
        <X :size="15" />
      </button>
    </div>
  </div>
</template>
