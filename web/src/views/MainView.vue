<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { CalendarDays, ChartGantt, Folder as FolderIcon, List as ListIcon, Pencil, Plus, SquareKanban, Table2, Trash2 } from '@lucide/vue'
import BoardView from '@/components/views/BoardView.vue'
import CalendarView from '@/components/views/CalendarView.vue'
import GanttView from '@/components/views/GanttView.vue'
import ListView from '@/components/views/ListView.vue'
import TableView from '@/components/views/TableView.vue'
import ViewToolbar from '@/components/views/ViewToolbar.vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import { ask, confirmDelete } from '@/composables/dialog'
import { useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import type { SavedView, ViewKind } from '@/lib/types'
import { usePrefs } from '@/stores/prefs'
import { useView } from '@/stores/view'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const prefs = usePrefs()
const view = useView()
const route = useRoute()
const router = useRouter()
const { openTask, goToList } = useTaskNav()

const KINDS: { kind: ViewKind; label: string; icon: unknown }[] = [
  { kind: 'list', label: 'Lista', icon: ListIcon },
  { kind: 'board', label: 'Tablero', icon: SquareKanban },
  { kind: 'table', label: 'Tabla', icon: Table2 },
  { kind: 'calendar', label: 'Calendario', icon: CalendarDays },
  { kind: 'gantt', label: 'Gantt', icon: ChartGantt },
]
const iconFor = (k: ViewKind) => KINDS.find((x) => x.kind === k)?.icon ?? ListIcon

const routeListId = computed(() => {
  const n = Number(route.params.listId)
  return Number.isInteger(n) && n !== 0 ? n : null
})
const routeKind = computed<ViewKind>(() => (route.params.view as ViewKind | undefined) || prefs.view)
const routeSavedId = computed(() => {
  const n = Number(route.query.v)
  return Number.isInteger(n) && n !== 0 ? n : null
})

/** Texto del buscador (se vacía al cambiar de lista). */
const searchText = ref('')

// Sincroniza la lista abierta con la URL; sin lista en la URL, abre la última usada o la primera.
watch(
  [routeListId, () => ws.loaded, () => ws.tree],
  async ([id, loaded]) => {
    if (!loaded) return
    if (id === null || !ws.findList(id)) {
      const last = prefs.lastListId
      const target = last !== null && ws.findList(last) ? last : ws.firstListId
      if (target !== null) {
        void router.replace({ name: 'list', params: { listId: String(target) }, query: route.query })
      } else {
        ws.listId = null
        if (id !== null) void router.replace({ name: 'home' })
      }
      return
    }
    if (ws.listId !== id) {
      ws.listId = id
      prefs.lastListId = id
      ws.search = ''
      searchText.value = ''
      await Promise.all([guard(() => ws.loadTasks()), guard(() => ws.loadViews())])
    }
  },
  { immediate: true },
)

// Abre la vista que indica la URL (tipo o vista guardada).
watch(
  [() => ws.listId, routeKind, routeSavedId, () => ws.views],
  ([listId, kind, savedId]) => {
    if (listId === null) return
    view.open(listId, kind, savedId)
  },
  { immediate: true },
)

function setKind(k: ViewKind) {
  prefs.view = k
  if (routeListId.value !== null) {
    void router.replace({ name: 'list', params: { listId: String(routeListId.value), view: k }, query: { task: route.query.task } })
  }
}

function openSaved(v: SavedView) {
  void router.replace({ name: 'list', params: { listId: String(v.list_id) }, query: { v: String(v.id), task: route.query.task } })
}

async function renameView(v: SavedView) {
  const name = await ask('Renombrar vista', v.name)
  if (name) await guard(() => view.rename(v.id, name))
}

async function deleteView(v: SavedView) {
  if (!(await confirmDelete(`¿Eliminar la vista «${v.name}»?`, 'Las tareas no se borran.'))) return
  await guard(() => view.remove(v.id))
  if (routeSavedId.value === v.id) setKind(v.kind)
}

// Búsqueda con espera para no consultar en cada tecla
let searchTimer: ReturnType<typeof setTimeout> | undefined
watch(searchText, (q) => {
  clearTimeout(searchTimer)
  searchTimer = setTimeout(() => {
    ws.search = q
    void guard(() => ws.loadTasks())
  }, 250)
})

async function addTask() {
  if (!ws.current) return addList()
  const title = await ask('Nueva tarea')
  if (!title) return
  const task = await guard(() => ws.createTask({ list_id: ws.current!.list.id, title }))
  if (task) openTask(task.id)
}

async function addList() {
  const name = await ask('Nueva lista')
  if (!name) return
  const list = await guard(() => ws.createList(name))
  if (list) goToList(list.id)
}
</script>

<template>
  <header id="header" data-tauri-drag-region="deep">
    <div id="crumbs">
      <template v-if="ws.current">
        <AvatarBadge :name="ws.current.space.name" :color="ws.current.space.color" />
        <span class="muted">{{ ws.current.space.name }}</span>
        <template v-if="ws.current.folder">
          <span class="sep">/</span>
          <span class="muted crumb-folder"><FolderIcon :size="14" />{{ ws.current.folder.name }}</span>
        </template>
        <span class="sep">/</span>
        <span class="list-name"><ListIcon :size="16" />{{ ws.current.list.name }}</span>
      </template>
    </div>
    <div class="tabs-row">
      <div class="tabs" role="tablist">
        <button
          v-for="k in KINDS"
          :key="k.kind"
          role="tab"
          :class="{ active: view.savedId === null && view.kind === k.kind }"
          @click="setKind(k.kind)"
        >
          <component :is="k.icon" :size="15" />{{ k.label }}
        </button>
        <span v-if="ws.views.length" class="tabs-sep" />
        <div
          v-for="v in ws.views"
          :key="v.id"
          class="saved-tab"
          :class="{ active: view.savedId === v.id }"
        >
          <button role="tab" @click="openSaved(v)"><component :is="iconFor(v.kind)" :size="15" />{{ v.name }}</button>
          <span class="saved-tab-actions">
            <button class="icon-btn" title="Renombrar vista" @click="renameView(v)"><Pencil :size="12" /></button>
            <button class="icon-btn danger" title="Eliminar vista" @click="deleteView(v)"><Trash2 :size="12" /></button>
          </span>
        </div>
      </div>
    </div>
    <ViewToolbar v-if="ws.current" v-model:search="searchText">
      <button class="primary" data-new-task @click="addTask"><Plus :size="14" />Tarea</button>
    </ViewToolbar>
    <div v-else class="toolbar">
      <div class="spacer" />
      <button class="primary" @click="addList"><Plus :size="14" />Lista</button>
    </div>
  </header>

  <section id="content" :class="{ 'content-calendar': view.kind === 'calendar', 'content-gantt': view.kind === 'gantt' }">
    <div v-if="ws.loaded && !ws.current" class="empty">
      <h2>Bienvenido a Elyptia</h2>
      <p>Crea una lista para empezar a añadir tareas.</p>
      <button class="primary" @click="addList"><Plus :size="14" />Nueva lista</button>
    </div>
    <template v-else-if="ws.current">
      <BoardView v-if="view.kind === 'board'" :list="ws.current.list" />
      <TableView v-else-if="view.kind === 'table'" :list="ws.current.list" />
      <CalendarView v-else-if="view.kind === 'calendar'" :list="ws.current.list" />
      <GanttView v-else-if="view.kind === 'gantt'" :list="ws.current.list" />
      <ListView v-else :list="ws.current.list" />
    </template>
  </section>
</template>
