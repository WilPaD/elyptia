<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { List as ListIcon, Plus, Search, SquareKanban } from '@lucide/vue'
import BoardView from '@/components/views/BoardView.vue'
import ListView from '@/components/views/ListView.vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import { ask } from '@/composables/dialog'
import { useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import { usePrefs, type ViewKind } from '@/stores/prefs'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const prefs = usePrefs()
const route = useRoute()
const router = useRouter()
const { openTask, goToList } = useTaskNav()

const routeListId = computed(() => {
  const n = Number(route.params.listId)
  return Number.isInteger(n) && n > 0 ? n : null
})
const view = computed<ViewKind>(() => (route.params.view as ViewKind | undefined) || prefs.view)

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
      await guard(() => ws.loadTasks())
    }
  },
  { immediate: true },
)

function setView(v: ViewKind) {
  prefs.view = v
  if (routeListId.value !== null) {
    void router.replace({ name: 'list', params: { listId: String(routeListId.value), view: v }, query: route.query })
  }
}

// Búsqueda con espera para no consultar en cada tecla
const searchText = ref('')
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
  <header id="header">
    <div id="crumbs">
      <template v-if="ws.current">
        <AvatarBadge :name="ws.current.space.name" :color="ws.current.space.color" />
        <span class="muted">{{ ws.current.space.name }}</span>
        <span class="sep">/</span>
        <span class="list-name"><ListIcon :size="16" />{{ ws.current.list.name }}</span>
      </template>
    </div>
    <div class="tabs-row">
      <div class="tabs" role="tablist">
        <button role="tab" :class="{ active: view === 'list' }" @click="setView('list')">
          <ListIcon :size="15" />Lista
        </button>
        <button role="tab" :class="{ active: view === 'board' }" @click="setView('board')">
          <SquareKanban :size="15" />Tablero
        </button>
      </div>
    </div>
    <div class="toolbar">
      <label class="search">
        <Search :size="14" />
        <input id="search" v-model="searchText" type="search" placeholder="Buscar tareas…" aria-label="Buscar tareas" />
      </label>
      <div class="spacer" />
      <label class="toggle"><input v-model="prefs.showClosed" type="checkbox" /> Mostrar cerradas</label>
      <button class="primary" @click="addTask">
        <Plus :size="14" />{{ ws.current ? 'Tarea' : 'Lista' }}
      </button>
    </div>
  </header>

  <section id="content">
    <div v-if="ws.loaded && !ws.current" class="empty">
      <h2>Bienvenido a Orbita</h2>
      <p>Crea una lista para empezar a añadir tareas.</p>
      <button class="primary" @click="addList"><Plus :size="14" />Nueva lista</button>
    </div>
    <template v-else-if="ws.current">
      <BoardView v-if="view === 'board'" :list="ws.current.list" />
      <ListView v-else :list="ws.current.list" />
    </template>
  </section>
</template>
