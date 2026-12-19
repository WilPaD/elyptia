<script setup lang="ts">
// Menú contextual propio de la aplicación: sustituye al del sistema con opciones según el sitio
// (tareas, listas, enlaces, campos de texto o fondo).
import { computed, nextTick, onBeforeUnmount, onMounted, ref, type Component } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  Check,
  ClipboardPaste,
  Copy,
  ExternalLink,
  FolderOpen,
  Inbox,
  Link2,
  Maximize2,
  Moon,
  Palette,
  Pencil,
  Plus,
  RefreshCw,
  RotateCcw,
  Scissors,
  Search,
  Settings,
  Sun,
  TextSelect,
  Trash2,
} from '@lucide/vue'
import { openPalette } from '@/composables/palette'
import { toast } from '@/composables/toast'
import { usePrefs } from '@/stores/prefs'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

interface MenuItem {
  label?: string
  icon?: Component
  hint?: string
  danger?: boolean
  disabled?: boolean
  separator?: boolean
  action?: () => void | Promise<void>
}

const prefs = usePrefs()
const session = useSession()
const ws = useWorkspace()
const router = useRouter()
const route = useRoute()

const open = ref(false)
const items = ref<MenuItem[]>([])
const style = ref<Record<string, string>>({})
const highlight = ref(-1)
const menuRef = ref<HTMLElement | null>(null)
let previousFocus: HTMLElement | null = null
let bound = false

const selectable = computed(() => items.value.map((it, i) => ({ it, i })).filter((x) => !x.it.separator && !x.it.disabled))

function maxMenuHeight() {
  return Math.min(window.innerHeight * 0.7, 460)
}

function place(px: number, py: number) {
  const el = menuRef.value
  const w = el?.offsetWidth ?? 230
  const h = Math.min(el?.offsetHeight ?? 260, maxMenuHeight())
  const margin = 8
  const left = Math.max(margin, Math.min(px, window.innerWidth - w - margin))
  const top = Math.max(margin, Math.min(py, window.innerHeight - h - margin))
  style.value = { left: `${Math.round(left)}px`, top: `${Math.round(top)}px` }
}

function bind() {
  if (bound) return
  bound = true
  document.addEventListener('mousedown', onPointer, true)
  document.addEventListener('keydown', onKey, true)
  window.addEventListener('resize', onResize)
  window.addEventListener('scroll', onScroll, true)
}
function unbind() {
  if (!bound) return
  bound = false
  document.removeEventListener('mousedown', onPointer, true)
  document.removeEventListener('keydown', onKey, true)
  window.removeEventListener('resize', onResize)
  window.removeEventListener('scroll', onScroll, true)
}

async function show(px: number, py: number, menu: MenuItem[]) {
  if (!menu.length) return
  previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null
  items.value = menu
  highlight.value = -1
  style.value = { left: `${px}px`, top: `${py}px` }
  open.value = true
  await nextTick()
  place(px, py)
  menuRef.value?.focus()
  bind()
}

function close(restoreFocus = false) {
  if (!open.value) return
  open.value = false
  unbind()
  if (restoreFocus) previousFocus?.focus()
}

function onPointer(e: MouseEvent) {
  const target = e.target as Node | null
  if (target && menuRef.value?.contains(target)) return
  close(false)
}
function onResize() {
  if (open.value) close(false)
}
function onScroll(e: Event) {
  if (!open.value) return
  const target = e.target
  if (target instanceof Node && menuRef.value?.contains(target)) return
  close(false)
}
function move(delta: number) {
  const list = selectable.value
  if (!list.length) return
  const at = list.findIndex((x) => x.i === highlight.value)
  const next = at < 0 ? (delta > 0 ? 0 : list.length - 1) : (at + delta + list.length) % list.length
  highlight.value = list[next]!.i
  void nextTick(() => menuRef.value?.querySelector('.context-item.highlight')?.scrollIntoView({ block: 'nearest' }))
}
function onKey(e: KeyboardEvent) {
  if (!open.value) return
  if (e.key === 'Escape') {
    e.preventDefault()
    e.stopPropagation()
    close(true)
  } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault()
    move(e.key === 'ArrowDown' ? 1 : -1)
  } else if (e.key === 'Home') {
    e.preventDefault()
    highlight.value = selectable.value[0]?.i ?? -1
  } else if (e.key === 'End') {
    e.preventDefault()
    highlight.value = selectable.value[selectable.value.length - 1]?.i ?? -1
  } else if (e.key === 'Enter') {
    e.preventDefault()
    const item = items.value[highlight.value]
    if (item) void run(item)
  }
}

async function run(item: MenuItem) {
  if (item.separator || item.disabled || !item.action) return
  const action = item.action
  close(false)
  try {
    await action()
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), 'error')
  }
}

// ---------- Portapapeles ----------

async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch {
    try {
      const ta = document.createElement('textarea')
      ta.value = text
      ta.style.position = 'fixed'
      ta.style.opacity = '0'
      document.body.appendChild(ta)
      ta.select()
      const ok = document.execCommand('copy')
      ta.remove()
      return ok
    } catch {
      return false
    }
  }
}

async function copyAndToast(text: string, message: string) {
  if (!text) return
  if (await copyText(text)) toast(message)
  else toast('No se pudo copiar al portapapeles', 'error')
}

function restoreDomSelection(el: HTMLElement, range: Range | null) {
  el.focus()
  if (!range) return
  const sel = window.getSelection()
  sel?.removeAllRanges()
  sel?.addRange(range)
}

function isTextForm(el: HTMLElement): el is HTMLInputElement | HTMLTextAreaElement {
  return el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement
}

function editableItem(el: HTMLElement): MenuItem[] | null {
  if (el instanceof HTMLInputElement) {
    const nonText = ['checkbox', 'radio', 'button', 'submit', 'reset', 'file', 'color', 'range', 'date', 'time', 'datetime-local', 'month', 'week', 'image', 'hidden']
    if (nonText.includes(el.type)) return null
  }
  const form = isTextForm(el)
  if (!form && !el.isContentEditable) return null

  const sel = window.getSelection()
  const selectedText = sel && !sel.isCollapsed ? sel.toString() : ''
  const saved = form
    ? { start: el.selectionStart ?? el.value.length, end: el.selectionEnd ?? el.value.length }
    : null
  const domRange = !form && sel && sel.rangeCount ? sel.getRangeAt(0).cloneRange() : null
  const readonly = form ? el.readOnly || el.disabled : !el.isContentEditable
  const hasSelection = form ? saved!.end > saved!.start : selectedText.length > 0

  const copy = async () => {
    if (form) {
      const input = el
      const range = saved!
      input.focus()
      input.setSelectionRange(range.start, range.end)
      if (await copyText(input.value.slice(range.start, range.end))) input.setSelectionRange(range.start, range.end)
      else toast('No se pudo copiar al portapapeles', 'error')
    } else if (await copyText(selectedText)) {
      restoreDomSelection(el, domRange)
    } else {
      toast('No se pudo copiar al portapapeles', 'error')
    }
  }

  const cut = async () => {
    if (readonly || !hasSelection) return
    if (form) {
      const input = el
      const range = saved!
      const text = input.value.slice(range.start, range.end)
      if (!(await copyText(text))) return
      input.focus()
      input.setRangeText('', range.start, range.end, 'start')
      input.dispatchEvent(new Event('input', { bubbles: true }))
    } else {
      restoreDomSelection(el, domRange)
      if (!document.execCommand('cut')) toast('No se pudo cortar el texto', 'error')
    }
  }

  const paste = async () => {
    if (readonly) return
    let text: string
    try {
      text = await navigator.clipboard.readText()
    } catch {
      toast('No se pudo leer el portapapeles', 'error')
      return
    }
    if (!text) return
    if (form) {
      const input = el
      const range = saved!
      input.focus()
      input.setSelectionRange(range.start, range.end)
      input.setRangeText(text, range.start, range.end, 'end')
      input.dispatchEvent(new Event('input', { bubbles: true }))
    } else {
      restoreDomSelection(el, domRange)
      if (!document.execCommand('insertText', false, text)) toast('No se pudo pegar el texto', 'error')
    }
  }

  const selectAll = () => {
    if (form) {
      el.focus()
      el.select()
    } else {
      el.focus()
      const range = document.createRange()
      range.selectNodeContents(el)
      const s = window.getSelection()
      s?.removeAllRanges()
      s?.addRange(range)
    }
  }

  return [
    { label: 'Cortar', icon: Scissors, disabled: readonly || !hasSelection, action: cut },
    { label: 'Copiar', icon: Copy, disabled: !hasSelection, action: copy },
    { label: 'Pegar', icon: ClipboardPaste, disabled: readonly, action: paste },
    { separator: true },
    { label: 'Seleccionar todo', icon: TextSelect, action: selectAll },
  ]
}

// ---------- Opciones por contexto ----------

function taskUrl(id: number, listId: number): string {
  const resolved = Number.isInteger(listId) && listId > 0
    ? router.resolve({ name: 'list', params: { listId: String(listId) }, query: { task: String(id) } }).href
    : router.resolve({ query: { ...route.query, task: String(id) } }).href
  return new URL(resolved, location.origin).href
}
function listUrl(id: number): string {
  return new URL(router.resolve({ name: 'list', params: { listId: String(id) } }).href, location.origin).href
}

function taskItems(el: HTMLElement): MenuItem[] {
  const id = Number(el.dataset.taskId)
  const listId = Number(el.dataset.taskList)
  const title = el.dataset.taskTitle || el.textContent?.trim() || ''
  const task = ws.tasks.find((t) => t.id === id)
  const out: MenuItem[] = [
    {
      label: 'Abrir tarea',
      icon: Maximize2,
      action: () => {
        if (route.name === 'list' && ws.listId === listId) void router.push({ query: { ...route.query, task: String(id) } })
        else void router.push({ name: 'list', params: { listId: String(listId) }, query: { task: String(id) } })
      },
    },
  ]
  if (task && ws.listId === listId) {
    out.push({
      label: task.is_done ? 'Reabrir tarea' : 'Completar tarea',
      icon: task.is_done ? RotateCcw : Check,
      action: () => {
        void ws.toggleDone(task, ws.current?.list.statuses ?? [])
      },
    })
  }
  out.push(
    { separator: true },
    { label: 'Copiar enlace de la tarea', icon: Link2, action: () => copyAndToast(taskUrl(id, listId), 'Enlace copiado') },
    { label: 'Copiar título', icon: Copy, action: () => copyAndToast(title, 'Título copiado') },
  )
  return out
}

function clickRowAction(root: Element | null, title: string) {
  const button = root?.querySelector<HTMLButtonElement>(`.row-actions button[title="${title}"]`)
  if (button) window.setTimeout(() => button.click(), 0)
}

function listItems(el: HTMLElement): MenuItem[] {
  const id = Number(el.dataset.listId)
  const node = el.closest<HTMLElement>('.list-node') ?? el.parentElement
  return [
    { label: 'Abrir lista', icon: FolderOpen, action: () => void router.push({ name: 'list', params: { listId: String(id) } }) },
    { label: 'Copiar enlace de la lista', icon: Link2, action: () => copyAndToast(listUrl(id), 'Enlace copiado') },
    { separator: true },
    { label: 'Renombrar lista', icon: Pencil, action: () => clickRowAction(node, 'Renombrar') },
    { label: 'Eliminar lista', icon: Trash2, danger: true, action: () => clickRowAction(node, 'Eliminar') },
  ]
}

function linkItems(el: HTMLAnchorElement): MenuItem[] {
  const href = el.href
  const internal = href.startsWith(location.origin)
  return [
    {
      label: internal ? 'Abrir' : 'Abrir enlace',
      icon: internal ? FolderOpen : ExternalLink,
      action: () => {
        if (internal) {
          const url = new URL(href)
          void router.push(url.pathname + url.search + url.hash)
        } else {
          window.open(href, '_blank', 'noopener,noreferrer')
        }
      },
    },
    { label: 'Copiar enlace', icon: Link2, action: () => copyAndToast(href, 'Enlace copiado') },
  ]
}

function generalItems(): MenuItem[] {
  const themeItem: MenuItem = {
    label: `Tema: ${prefs.paletteInfo.label}`,
    icon: Palette,
    hint: 'Siguiente',
    action: () => prefs.cyclePalette(),
  }
  const modeItem: MenuItem = {
    label: `Modo: ${prefs.mode === 'dark' ? 'Oscuro' : 'Claro'}`,
    icon: prefs.mode === 'dark' ? Moon : Sun,
    hint: 'Cambiar',
    action: () => prefs.toggleMode(),
  }
  if (!session.authenticated) return [themeItem, modeItem]
  const out: MenuItem[] = []
  const newTask = document.querySelector<HTMLElement>('[data-new-task]')
  if (newTask) out.push({ label: 'Nueva tarea', icon: Plus, action: () => newTask.click() })
  out.push(
    { label: 'Buscar…', icon: Search, hint: 'Ctrl K', action: () => openPalette() },
    {
      label: 'Actualizar',
      icon: RefreshCw,
      action: async () => {
        await ws.refresh()
        toast('Datos actualizados')
      },
    },
    themeItem,
    modeItem,
    { separator: true },
    { label: 'Bandeja', icon: Inbox, action: () => void router.push({ name: 'inbox' }) },
    { label: 'Ajustes', icon: Settings, action: () => void router.push({ name: 'settings' }) },
  )
  return out
}

function flatten(sections: MenuItem[][]): MenuItem[] {
  const out: MenuItem[] = []
  for (const section of sections) {
    if (!section.length) continue
    if (out.length && !out[out.length - 1]?.separator) out.push({ separator: true })
    out.push(...section)
  }
  while (out.length && out[out.length - 1]?.separator) out.pop()
  return out
}

function onContextMenu(e: MouseEvent) {
  e.preventDefault()
  e.stopPropagation()
  const target = e.target instanceof Element ? e.target : null
  if (!target) return

  let px = e.clientX
  let py = e.clientY
  if (px === 0 && py === 0) {
    const r = target.getBoundingClientRect()
    px = r.left + 12
    py = r.top + 12
  }

  const editable = target.closest<HTMLElement>('input, textarea, [contenteditable="true"], [contenteditable=""], [contenteditable="plaintext-only"]')
  if (editable) {
    const menu = editableItem(editable)
    if (menu) {
      void show(px, py, menu)
      return
    }
  }

  const selected = window.getSelection()?.toString().trim() ?? ''
  const sections: MenuItem[][] = []
  if (selected) {
    sections.push([
      { label: 'Copiar selección', icon: Copy, action: () => copyAndToast(selected, 'Texto copiado') },
    ])
  }

  const taskEl = target.closest<HTMLElement>('[data-task-id]')
  const listEl = target.closest<HTMLElement>('[data-list-id]')
  if (taskEl) sections.push(taskItems(taskEl))
  else if (listEl) sections.push(listItems(listEl))
  else {
    const linkEl = target.closest<HTMLAnchorElement>('a[href]')
    if (linkEl) sections.push(linkItems(linkEl))
    else sections.push(generalItems())
  }
  void show(px, py, flatten(sections))
}

onMounted(() => document.addEventListener('contextmenu', onContextMenu, true))
onBeforeUnmount(() => {
  document.removeEventListener('contextmenu', onContextMenu, true)
  unbind()
})
</script>

<template>
  <Teleport to="body">
    <div
      v-if="open"
      ref="menuRef"
      class="context-menu"
      :style="style"
      role="menu"
      tabindex="-1"
      @contextmenu.prevent
    >
      <template v-for="(item, i) in items" :key="i">
        <div v-if="item.separator" class="context-sep" role="separator" />
        <button
          v-else
          type="button"
          class="context-item"
          :class="{ highlight: highlight === i, danger: item.danger }"
          role="menuitem"
          :disabled="item.disabled"
          @mouseenter="highlight = i"
          @click="run(item)"
        >
          <component :is="item.icon" v-if="item.icon" :size="15" />
          <span class="context-item-label">{{ item.label }}</span>
          <span v-if="item.hint" class="context-item-hint">{{ item.hint }}</span>
        </button>
      </template>
    </div>
  </Teleport>
</template>
