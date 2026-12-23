<script setup lang="ts">
// Paleta de comandos: buscar tareas, saltar a listas y crear tareas con una línea.
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { CirclePlus, FileText, GraduationCap, Folder as FolderIcon, Inbox, LayoutDashboard, List as ListIcon, Moon, Palette, Settings, SquareCheck, Sun } from '@lucide/vue'
import StatusPill from '@/components/ui/StatusPill.vue'
import { openOnboarding } from '@/composables/onboarding'
import { closePalette, paletteInitial } from '@/composables/palette'
import { useTaskNav } from '@/composables/navigation'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import { localToday } from '@/lib/format'
import { parseQuickTask } from '@/lib/quickParse'
import type { Task } from '@/lib/types'
import { THEMES, usePrefs } from '@/stores/prefs'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

interface Item {
  id: string
  section: string
  label: string
  hint?: string
  icon: unknown
  /** Muestra de colores para los comandos de tema. */
  swatches?: string[]
  task?: Task
  chips?: string[]
  run: () => void | Promise<void>
}

const ws = useWorkspace()
const prefs = usePrefs()
const session = useSession()
const router = useRouter()
const { openTask, goToList } = useTaskNav()

const text = ref(paletteInitial.value)
const input = ref<HTMLInputElement | null>(null)
const found = ref<Task[]>([])
const selected = ref(0)

onMounted(async () => {
  await nextTick()
  input.value?.focus()
})

// Búsqueda de tareas en todos los espacios
let timer: ReturnType<typeof setTimeout> | undefined
watch(text, (q) => {
  selected.value = 0
  clearTimeout(timer)
  if (!q.trim()) {
    found.value = []
    return
  }
  timer = setTimeout(async () => {
    found.value = (await guard(() => api.tasks({ q: q.trim(), limit: 8 }))) ?? []
  }, 150)
})

const allMembers = computed(() => {
  const seen = new Map<number, { id: number; username: string; name: string }>()
  for (const s of ws.tree) for (const m of s.members) seen.set(m.id, m)
  return [...seen.values()]
})

const parsed = computed(() =>
  parseQuickTask(text.value, { today: localToday(), meId: session.user?.id ?? null, members: allMembers.value }),
)

/** Lista donde se crea: la indicada con `lista:`, la abierta o la primera. */
const targetList = computed(() => {
  const name = parsed.value.list?.toLowerCase()
  if (name) {
    for (const s of ws.tree) {
      const l = s.lists.find((x) => x.name.toLowerCase() === name) ?? s.lists.find((x) => x.name.toLowerCase().startsWith(name))
      if (l) return l
    }
    return null
  }
  return ws.current?.list ?? ws.tree.find((s) => s.lists.length)?.lists[0] ?? null
})

async function createTask() {
  const p = parsed.value
  const list = targetList.value
  if (!list) {
    toast(p.list ? `No existe la lista «${p.list}»` : 'Crea primero una lista', 'error')
    return
  }
  const task = await guard(() =>
    ws.createTask({
      list_id: list.id,
      title: p.title,
      due_date: p.due_date,
      start_date: p.start_date,
      priority: p.priority,
      tags: p.tags.length ? p.tags : undefined,
      assignees: p.assignees.length ? p.assignees : undefined,
      recurrence: p.recurrence,
    }),
  )
  if (!task) return
  closePalette()
  if (list.id !== ws.listId) goToList(list.id)
  toast(`Tarea creada en «${list.name}»`)
}

const items = computed<Item[]>(() => {
  const q = text.value.trim().toLowerCase()
  const out: Item[] = []
  if (parsed.value.title) {
    out.push({
      id: 'create',
      section: 'Crear',
      label: `Crear tarea «${parsed.value.title}»`,
      hint: targetList.value ? `en ${targetList.value.name}` : parsed.value.list ? `lista «${parsed.value.list}» no encontrada` : '',
      chips: parsed.value.chips,
      icon: CirclePlus,
      run: createTask,
    })
  }
  for (const t of found.value) {
    out.push({
      id: `t${t.id}`,
      section: 'Tareas',
      label: t.title,
      hint: t.list_name,
      task: t,
      icon: SquareCheck,
      run: () => {
        closePalette()
        if (t.list_id !== ws.listId) goToList(t.list_id)
        openTask(t.id)
      },
    })
  }
  for (const s of ws.tree) {
    for (const l of s.lists) {
      const folder = s.folders.find((f) => f.id === l.folder_id)
      const path = [s.name, folder?.name].filter(Boolean).join(' / ')
      if (!q || l.name.toLowerCase().includes(q)) {
        out.push({
          id: `l${l.id}`,
          section: 'Listas',
          label: l.name,
          hint: path,
          icon: folder ? FolderIcon : ListIcon,
          run: () => {
            closePalette()
            goToList(l.id)
          },
        })
      }
    }
  }
  for (const d of ws.docs) {
    if (q && d.title.toLowerCase().includes(q)) {
      out.push({
        id: `d${d.id}`,
        section: 'Docs',
        label: d.title,
        hint: ws.findSpace(d.space_id)?.name,
        icon: FileText,
        run: () => {
          closePalette()
          void router.push({ name: 'doc', params: { docId: d.id } })
        },
      })
    }
  }
  for (const sp of ws.tree) {
    const label = `${sp.name}: paneles, sprints y automatizaciones`
    if (q && label.toLowerCase().includes(q)) {
      out.push({
        id: `s${sp.id}`,
        section: 'Espacios',
        label,
        icon: LayoutDashboard,
        run: () => {
          closePalette()
          void router.push({ name: 'space', params: { spaceId: sp.id } })
        },
      })
    }
  }
  const actions: Item[] = [
    { id: 'a-inbox', section: 'Ir a', label: 'Bandeja de entrada', icon: Inbox, run: () => go('inbox') },
    { id: 'a-settings', section: 'Ir a', label: 'Ajustes', icon: Settings, run: () => go('settings') },
    {
      id: 'a-intro',
      section: 'Ir a',
      label: 'Ver la introducción',
      icon: GraduationCap,
      run: () => {
        closePalette()
        openOnboarding()
      },
    },
    {
      id: 'a-mode-light',
      section: 'Apariencia',
      label: 'Modo claro',
      icon: Sun,
      run: () => {
        prefs.setMode('light')
        closePalette()
      },
    },
    {
      id: 'a-mode-dark',
      section: 'Apariencia',
      label: 'Modo oscuro',
      icon: Moon,
      run: () => {
        prefs.setMode('dark')
        closePalette()
      },
    },
    ...THEMES.map((t) => ({
      id: `a-theme-${t.id}`,
      section: 'Tema',
      label: `Tema ${t.label}`,
      swatches: t.swatches[prefs.mode].slice(0, 3),
      icon: Palette,
      run: () => {
        prefs.setPalette(t.id)
        closePalette()
      },
    })),
  ]
  out.push(...actions.filter((a) => !q || a.label.toLowerCase().includes(q)))
  return out.slice(0, 30)
})

function go(name: string) {
  closePalette()
  void router.push({ name })
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'ArrowDown') {
    e.preventDefault()
    selected.value = Math.min(selected.value + 1, items.value.length - 1)
    scrollSelected()
  } else if (e.key === 'ArrowUp') {
    e.preventDefault()
    selected.value = Math.max(selected.value - 1, 0)
    scrollSelected()
  } else if (e.key === 'Enter') {
    e.preventDefault()
    void items.value[selected.value]?.run()
  } else if (e.key === 'Escape') {
    e.preventDefault()
    closePalette()
  }
}

async function scrollSelected() {
  await nextTick()
  document.querySelector('.palette-item.selected')?.scrollIntoView({ block: 'nearest' })
}

function sectionStart(i: number) {
  return i === 0 || items.value[i - 1]!.section !== items.value[i]!.section
}
</script>

<template>
  <div class="modal-backdrop palette-backdrop" @mousedown.self="closePalette()">
    <div class="palette" role="dialog" aria-label="Buscar o crear">
      <input
        ref="input"
        v-model="text"
        class="palette-input"
        placeholder="Busca tareas y listas, o escribe una tarea nueva…"
        aria-label="Buscar o crear"
        @keydown="onKey"
      />
      <div class="palette-results">
        <template v-for="(item, i) in items" :key="item.id">
          <div v-if="sectionStart(i)" class="palette-section">{{ item.section }}</div>
          <button
            class="palette-item"
            :class="{ selected: i === selected }"
            @mouseenter="selected = i"
            @click="item.run()"
          >
            <span v-if="item.swatches" class="theme-swatches palette-swatches" aria-hidden="true">
              <i v-for="c in item.swatches" :key="c" :style="{ background: c }" />
            </span>
            <component :is="item.icon" v-else :size="15" class="palette-icon" />
            <span class="palette-label">{{ item.label }}</span>
            <span v-for="c in item.chips ?? []" :key="c" class="palette-chip">{{ c }}</span>
            <StatusPill v-if="item.task" :name="item.task.status_name" :color="item.task.status_color" small />
            <span v-if="item.hint" class="palette-hint">{{ item.hint }}</span>
          </button>
        </template>
        <p v-if="!items.length" class="muted small pad">Sin resultados.</p>
      </div>
      <div class="palette-help">
        <span><kbd>↑</kbd><kbd>↓</kbd> moverse</span>
        <span><kbd>Enter</kbd> abrir</span>
        <span>Crear: <code>vence:viernes</code> <code>!alta</code> <code>#etiqueta</code> <code>@yo</code> <code>lista:Nombre</code> <code>repite:semanal</code></span>
      </div>
    </div>
  </div>
</template>
