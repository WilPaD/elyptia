<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import {
  Camera,
  Check,
  ChevronDown,
  CircleDot,
  Download,
  Ellipsis,
  Power,
  RefreshCw,
  FilePlus,
  LayoutDashboard,
  LayoutTemplate,
  Folder as FolderIcon,
  FolderKanban,
  FolderOpen,
  FolderPlus,
  Inbox,
  ListPlus,
  LogOut,
  Moon,
  Pencil,
  Plus,
  Search,
  Server,
  Settings,
  Square,
  Sun,
  Timer,
  Trash2,
  Users,
} from '@lucide/vue'
import markDark from '@assets/mark-icon-dark.svg'
import markLight from '@assets/mark-icon-light.svg'
import SyncStatus from '@/components/SyncStatus.vue'
import DocTree from '@/components/docs/DocTree.vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import PopoverMenu from '@/components/ui/PopoverMenu.vue'
import { ask, confirmDelete } from '@/composables/dialog'
import { dragging, useTaskNav } from '@/composables/navigation'
import { openPalette } from '@/composables/palette'
import { applyUpdate, canInstall, promptInstall, updateReady } from '@/composables/pwa'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import { fmtClock } from '@/lib/format'
import { desktopInvoke, mainDesktopWindow, type DesktopState } from '@/lib/desktop'
import { prefetchForOffline } from '@/lib/prefetch'
import type { Folder, List, SpaceTree, Task } from '@/lib/types'
import { THEMES, usePrefs, type PaletteId } from '@/stores/prefs'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const emit = defineEmits<{ navigate: [] }>()

const ws = useWorkspace()
const prefs = usePrefs()
const session = useSession()
const router = useRouter()
const route = useRoute()
const { goToList, openTask, openTaskId } = useTaskNav()
const addMenu = ref<number | null>(null)
const themeMenu = ref(false)
const appMenu = ref(false)
const themeIcon = computed(() => (prefs.mode === 'dark' ? Moon : Sun))
const desktopWin = mainDesktopWindow()
const desktopMode = ref<string | null>(null)
const quitOnClose = ref(false)
const trayIcon = ref<'auto' | 'light' | 'dark'>('auto')

function choosePalette(id: PaletteId) {
  prefs.setPalette(id)
  themeMenu.value = false
}

// ---------- Menú de la app de escritorio (sustituye la barra nativa) ----------
async function loadDesktopState() {
  if (!desktopWin) return
  try {
    const st = await desktopInvoke<DesktopState>('desktop_state')
    desktopMode.value = st.mode
    quitOnClose.value = st.quitOnClose
    trayIcon.value = st.trayIcon
  } catch {
    // Sin estado disponible se muestran los valores por defecto.
  }
}

async function desktopAction(action: string, value?: string) {
  if (!desktopWin) return
  appMenu.value = false
  try {
    await desktopInvoke('desktop_action', { action, value: value ?? null })
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), 'error')
  }
}

async function toggleKeepRunning() {
  if (!desktopWin) return
  const next = !quitOnClose.value
  try {
    await desktopInvoke('desktop_action', { action: 'set-quit-on-close', value: String(next) })
    quitOnClose.value = next
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), 'error')
  }
}

async function chooseTrayIcon(choice: 'auto' | 'light' | 'dark') {
  if (!desktopWin) return
  try {
    await desktopInvoke('desktop_action', { action: 'set-tray-icon', value: choice })
    trayIcon.value = choice
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), 'error')
  }
}

watch(appMenu, (open) => {
  if (open) void loadDesktopState()
})
if (desktopWin) onMounted(() => void loadDesktopState())

// Cronómetro del temporizador en marcha
const now = ref(Date.now())
let tick: ReturnType<typeof setInterval> | undefined
onMounted(() => (tick = setInterval(() => (now.value = Date.now()), 1000)))
onBeforeUnmount(() => clearInterval(tick))
const elapsed = computed(() => (ws.timer ? (now.value - Date.parse(ws.timer.started_at)) / 1000 : 0))

function listsOf(space: SpaceTree, folderId: number | null): List[] {
  return space.lists.filter((l) => l.folder_id === folderId)
}

// ---------- Tareas desplegables de cada lista en el árbol ----------
const listTasks = ref<Record<number, Task[]>>({})
const loadingTasks = ref<Record<number, boolean>>({})
const isListExpanded = (listId: number) => prefs.expandedLists.includes(listId)
const tasksOf = (listId: number): Task[] => listTasks.value[listId] ?? []

async function fetchListTasks(listId: number) {
  if (loadingTasks.value[listId]) return
  const silent = listId in listTasks.value
  if (!silent) loadingTasks.value = { ...loadingTasks.value, [listId]: true }
  try {
    const tasks = await api.tasks({ list_id: listId, top_level: true })
    listTasks.value = { ...listTasks.value, [listId]: tasks }
  } catch {
    // Sin conexión o sin acceso: se conserva lo que ya hubiera.
  } finally {
    if (!silent) {
      const next = { ...loadingTasks.value }
      delete next[listId]
      loadingTasks.value = next
    }
  }
}

function toggleListTasks(listId: number) {
  const opening = !prefs.expandedLists.includes(listId)
  prefs.toggleList(listId)
  if (opening) void fetchListTasks(listId)
}

function openSideTask(task: Task) {
  if (route.name === 'list' && ws.listId === task.list_id) openTask(task.id)
  else
    void router.push({
      name: 'list',
      params: { listId: String(task.list_id) },
      query: { task: String(task.id) },
    })
  emit('navigate')
}

function refreshExpandedTasks() {
  if (!ws.loaded) return
  const ids = new Set(ws.tree.flatMap((s) => s.lists.map((l) => l.id)))
  for (const id of prefs.expandedLists) {
    if (ids.has(id)) void fetchListTasks(id)
  }
}

watch(
  () => [ws.workspaceId, ws.loaded] as const,
  ([workspaceId, loaded], old) => {
    if (old && old[0] !== workspaceId) {
      listTasks.value = {}
      loadingTasks.value = {}
    }
    if (loaded) refreshExpandedTasks()
  },
  { immediate: true },
)
watch(
  () => ws.remoteTick,
  () => refreshExpandedTasks(),
)
watch(
  () => ws.tasks,
  () => refreshExpandedTasks(),
)

async function logout() {
  await guard(() => session.logout())
  await router.push({ name: 'login' })
}

// ---------- Arrastrar listas a otra carpeta o espacio ----------
// Con eventos de puntero (como el calendario): funciona igual en el navegador y en la app de
// escritorio. Destinos: una carpeta (`folder:id:espacio`) o la cabecera de un espacio (`space:id`).

const listDrag = ref<{ list: List; x: number; y: number; moved: boolean } | null>(null)
const dropTarget = ref<string | null>(null)
let suppressClick = false

function dropAt(x: number, y: number): string | null {
  return document.elementFromPoint(x, y)?.closest<HTMLElement>('[data-drop]')?.dataset.drop ?? null
}

function onListPointerDown(e: PointerEvent, list: List) {
  // Con el dedo, deslizar es desplazar la barra.
  if (e.button !== 0 || e.pointerType === 'touch' || (e.target as HTMLElement).closest('.row-actions, .caret')) return
  listDrag.value = { list, x: e.clientX, y: e.clientY, moved: false }
  document.addEventListener('pointermove', onListPointerMove)
  document.addEventListener('pointerup', onListPointerUp, { once: true })
}

function onListPointerMove(e: PointerEvent) {
  const d = listDrag.value
  if (!d) return
  if (!d.moved && Math.hypot(e.clientX - d.x, e.clientY - d.y) > 6) {
    d.moved = true
    dragging.value = true
  }
  if (d.moved) {
    d.x = e.clientX
    d.y = e.clientY
    dropTarget.value = dropAt(e.clientX, e.clientY)
  }
}

async function onListPointerUp(e: PointerEvent) {
  document.removeEventListener('pointermove', onListPointerMove)
  const d = listDrag.value
  listDrag.value = null
  dropTarget.value = null
  dragging.value = false
  if (!d?.moved) return
  suppressClick = true
  const target = dropAt(e.clientX, e.clientY)
  if (!target) return
  const [kind, a, b] = target.split(':')
  const folderId = kind === 'folder' ? Number(a) : null
  const spaceId = kind === 'folder' ? Number(b) : Number(a)
  if (folderId === d.list.folder_id && spaceId === d.list.space_id) return
  await guard(() => ws.moveList(d.list.id, folderId, spaceId === d.list.space_id ? undefined : spaceId))
  if (folderId !== null) prefs.collapsedFolders.includes(folderId) && prefs.toggleFolder(folderId)
}

/** Tras arrastrar, el clic que sigue no abre la lista. */
function onListClick(e: MouseEvent) {
  if ((e.target as HTMLElement).closest('.caret')) return
  if (suppressClick) {
    suppressClick = false
    e.preventDefault()
    e.stopImmediatePropagation()
    return
  }
  emit('navigate')
}

onBeforeUnmount(() => document.removeEventListener('pointermove', onListPointerMove))

async function addSpace() {
  const name = await ask('Nuevo espacio')
  if (!name) return
  const list = await guard(() => ws.createSpace(name))
  if (list) goToList(list.id)
}

// ---------- Workspaces ----------

const workspaceMenu = ref(false)

async function switchWorkspace(id: number) {
  workspaceMenu.value = false
  if (id === ws.workspaceId) return
  const ok = await guard(() => ws.switchWorkspace(id, session.user!.id))
  if (ok) {
    void router.push({ name: 'home' })
    setTimeout(() => void prefetchForOffline(ws.tree, ws.docs), 3000)
  }
}

async function createWorkspace() {
  workspaceMenu.value = false
  const name = await ask('Nuevo espacio de trabajo')
  if (!name || !session.user) return
  const created = await guard(() => ws.createWorkspace(name, session.user!.id))
  if (created) {
    void router.push({ name: 'home' })
    setTimeout(() => void prefetchForOffline(ws.tree, ws.docs), 3000)
  }
}

async function renameWorkspace() {
  workspaceMenu.value = false
  const current = ws.activeWorkspace
  if (!current) return
  const name = await ask('Renombrar espacio de trabajo', current.name)
  if (name) await guard(() => ws.renameWorkspace(current.id, name))
}

const canManageWorkspace = computed(() => ws.can('workspace.manage'))

async function addList(space: SpaceTree, folder: Folder | null = null) {
  addMenu.value = null
  const name = await ask(folder ? `Nueva lista en ${folder.name}` : `Nueva lista en ${space.name}`)
  if (!name) return
  const list = await guard(() => ws.createList(name, space.id, folder?.id ?? null))
  if (!list) return
  prefs.expandSpace(space.id)
  goToList(list.id)
  emit('navigate')
}

async function addFolder(space: SpaceTree) {
  addMenu.value = null
  const name = await ask(`Nueva carpeta en ${space.name}`)
  if (!name) return
  await guard(() => ws.createFolder(space.id, name))
  prefs.expandSpace(space.id)
}

async function addDoc(space: SpaceTree, list: List | null = null) {
  addMenu.value = null
  const title = await ask(list ? `Nuevo doc en la lista ${list.name}` : `Nuevo doc en ${space.name}`)
  if (!title) return
  const doc = await guard(() => ws.createDoc(space.id, title, { list_id: list?.id ?? null }))
  if (!doc) return
  prefs.expandSpace(space.id)
  void router.push({ name: 'doc', params: { docId: doc.id } })
  emit('navigate')
}

async function saveListTemplate(list: List) {
  const name = await ask('Guardar la lista como plantilla', list.name)
  if (!name) return
  const tpl = await guard(() => api.saveListTemplate(list.id, name))
  if (tpl) toast(`Plantilla «${tpl.name}» guardada. Úsala desde Plantillas del espacio.`)
}

const isSpacePage = (id: number) => route.name === 'space' && Number(route.params.spaceId) === id

async function renameSpace(space: SpaceTree) {
  const name = await ask('Renombrar espacio', space.name)
  if (name) await guard(() => ws.renameSpace(space.id, name))
}

async function removeSpace(space: SpaceTree) {
  if (await confirmDelete(`¿Eliminar «${space.name}»?`, 'Se borrarán todas sus carpetas, listas y tareas.')) {
    await guard(() => ws.deleteSpace(space.id))
  }
}

async function renameFolder(folder: Folder) {
  const name = await ask('Renombrar carpeta', folder.name)
  if (name) await guard(() => ws.renameFolder(folder.id, name))
}

async function removeFolder(folder: Folder) {
  if (await confirmDelete(`¿Eliminar la carpeta «${folder.name}»?`, 'Se borrarán sus listas y tareas.')) {
    await guard(() => ws.deleteFolder(folder.id))
  }
}

async function renameList(list: List) {
  const name = await ask('Renombrar lista', list.name)
  if (name) await guard(() => ws.renameList(list.id, name))
}

async function removeList(list: List) {
  if (await confirmDelete(`¿Eliminar «${list.name}»?`, 'Se borrarán todas sus tareas.')) {
    await guard(() => ws.deleteList(list.id))
  }
}
</script>

<template>
  <aside id="sidebar">
    <div class="ws" data-tauri-drag-region="deep">
      <img class="ws-logo" :src="prefs.isDark ? markDark : markLight" alt="" />
      <PopoverMenu v-model:open="workspaceMenu" width="260px">
        <template #trigger="{ toggle }">
          <button class="ws-switch" type="button" title="Cambiar de espacio de trabajo" @click="toggle">
            <span class="ws-pick">
              <AvatarBadge
                v-if="ws.activeWorkspace"
                :name="ws.activeWorkspace.name"
                :color="ws.activeWorkspace.color"
                round
              />
              <span class="ws-current">{{ ws.activeWorkspace?.name ?? 'Elyptia' }}</span>
            </span>
            <ChevronDown :size="14" class="muted" />
          </button>
        </template>
        <div class="menu-list ws-menu">
          <div class="ws-menu-label">Espacios de trabajo</div>
          <button
            v-for="w in ws.workspaces"
            :key="w.id"
            class="menu-item ws-item"
            :class="{ active: w.id === ws.workspaceId }"
            @click="switchWorkspace(w.id)"
          >
            <AvatarBadge :name="w.name" :color="w.color" round />
            <span class="ws-item-name">{{ w.name }}</span>
            <Check v-if="w.id === ws.workspaceId" :size="14" />
          </button>
          <div class="ws-menu-sep" />
          <RouterLink
            :to="{ name: 'settings', params: { section: 'workspace' } }"
            class="menu-item"
            @click="workspaceMenu = false; emit('navigate')"
          >
            <Users :size="14" />Miembros e invitaciones
          </RouterLink>
          <button v-if="canManageWorkspace" class="menu-item" @click="renameWorkspace">
            <Pencil :size="14" />Renombrar espacio de trabajo
          </button>
          <button class="menu-item" @click="createWorkspace">
            <Plus :size="14" />Crear espacio de trabajo
          </button>
        </div>
      </PopoverMenu>
    </div>

    <nav class="side-nav">
      <button class="side-link" @click="openPalette()">
        <Search :size="15" /><span>Buscar</span><kbd>Ctrl K</kbd>
      </button>
      <RouterLink :to="{ name: 'inbox' }" class="side-link" @click="emit('navigate')">
        <Inbox :size="15" /><span>Bandeja</span>
        <span v-if="ws.unread" class="side-badge">{{ ws.unread > 99 ? '99+' : ws.unread }}</span>
      </RouterLink>
    </nav>

    <div class="side-section">
      <span>Espacios</span>
      <button v-if="ws.can('spaces.create')" class="icon-btn" title="Nuevo espacio" aria-label="Nuevo espacio" @click="addSpace">
        <Plus :size="14" />
      </button>
    </div>

    <nav id="tree">
      <div
        v-for="space in ws.tree"
        :key="space.id"
        class="space"
        :class="{ collapsed: prefs.collapsedSpaces.includes(space.id) }"
      >
        <div class="space-row" :data-drop="`space:${space.id}`" :class="{ 'drop-here': dropTarget === `space:${space.id}` }" @click="prefs.toggleSpace(space.id)">
          <button class="caret" aria-label="Plegar"><ChevronDown :size="14" /></button>
          <AvatarBadge :name="space.name" :color="space.color" />
          <span class="name">{{ space.name }}</span>
          <span class="row-actions" :class="{ forced: addMenu === space.id }" @click.stop>
            <PopoverMenu :open="addMenu === space.id" width="190px" align="right" @update:open="addMenu = $event ? space.id : null">
              <template #trigger>
                <button class="icon-btn" title="Añadir" @click="addMenu = addMenu === space.id ? null : space.id">
                  <Plus :size="14" />
                </button>
              </template>
              <div class="menu-list">
                <button class="menu-item" @click="addList(space)"><ListPlus :size="14" />Nueva lista</button>
                <button class="menu-item" @click="addFolder(space)"><FolderPlus :size="14" />Nueva carpeta</button>
                <button class="menu-item" @click="addDoc(space)"><FilePlus :size="14" />Nuevo doc</button>
              </div>
            </PopoverMenu>
            <button v-if="space.role === 'owner'" class="icon-btn" title="Renombrar" @click="renameSpace(space)"><Pencil :size="13" /></button>
            <button v-if="space.role === 'owner'" class="icon-btn danger" title="Eliminar" @click="removeSpace(space)"><Trash2 :size="13" /></button>
          </span>
        </div>
        <div class="lists">
          <RouterLink
            :to="{ name: 'space', params: { spaceId: space.id } }"
            class="list-row"
            :class="{ active: isSpacePage(space.id) }"
            @click="emit('navigate')"
          >
            <LayoutDashboard :size="14" /><span class="name">Panel, sprints y más</span>
          </RouterLink>
          <div
            v-for="folder in space.folders"
            :key="`f${folder.id}`"
            class="folder"
            :class="{ collapsed: prefs.collapsedFolders.includes(folder.id) }"
          >
            <div
              class="folder-row"
              :data-drop="`folder:${folder.id}:${space.id}`"
              :class="{ 'drop-here': dropTarget === `folder:${folder.id}:${space.id}` }"
              @click="prefs.toggleFolder(folder.id)"
            >
              <button class="caret" aria-label="Plegar"><ChevronDown :size="13" /></button>
              <FolderIcon :size="14" />
              <span class="name">{{ folder.name }}</span>
              <span class="row-actions" @click.stop>
                <button class="icon-btn" title="Nueva lista" @click="addList(space, folder)"><Plus :size="13" /></button>
                <button class="icon-btn" title="Renombrar" @click="renameFolder(folder)"><Pencil :size="13" /></button>
                <button class="icon-btn danger" title="Eliminar" @click="removeFolder(folder)"><Trash2 :size="13" /></button>
              </span>
            </div>
            <div class="folder-lists">
              <div
                v-for="list in listsOf(space, folder.id)"
                :key="list.id"
                class="list-node"
                :class="{ collapsed: !isListExpanded(list.id) }"
              >
                <RouterLink
                  :to="{ name: 'list', params: { listId: list.id } }"
                  class="list-row in-folder"
                  :class="{ active: route.name === 'list' && list.id === ws.listId, dragged: listDrag?.moved && listDrag.list.id === list.id }"
                  :data-list-id="list.id"
                  :data-list-name="list.name"
                  title="Arrastra para moverla a otra carpeta o espacio"
                  draggable="false"
                  @pointerdown="onListPointerDown($event, list)"
                  @click.capture="onListClick"
                >
                  <button
                    type="button"
                    class="caret"
                    :aria-label="isListExpanded(list.id) ? 'Plegar tareas' : 'Desplegar tareas'"
                    :aria-expanded="isListExpanded(list.id)"
                    @click.prevent.stop="toggleListTasks(list.id)"
                    @pointerdown.stop
                  >
                    <ChevronDown :size="13" />
                  </button>
                  <FolderOpen v-if="isListExpanded(list.id)" :size="14" />
                  <FolderKanban v-else :size="14" />
                  <span class="name">{{ list.name }}</span>
                  <span class="row-actions" @click.prevent.stop>
                    <button class="icon-btn" title="Nuevo doc en esta lista" @click="addDoc(space, list)"><FilePlus :size="13" /></button>
                    <button class="icon-btn" title="Guardar como plantilla" @click="saveListTemplate(list)"><LayoutTemplate :size="13" /></button>
                    <button class="icon-btn" title="Renombrar" @click="renameList(list)"><Pencil :size="13" /></button>
                    <button class="icon-btn danger" title="Eliminar" @click="removeList(list)"><Trash2 :size="13" /></button>
                  </span>
                </RouterLink>
                <div v-if="isListExpanded(list.id)" class="list-tasks in-folder">
                  <div v-if="loadingTasks[list.id] && !tasksOf(list.id).length" class="side-task-empty">Cargando…</div>
                  <template v-else>
                    <button
                      v-for="t in tasksOf(list.id)"
                      :key="t.id"
                      type="button"
                      class="side-task"
                      :class="{ done: t.is_done, active: openTaskId === t.id }"
                      :title="t.title"
                      :data-task-id="t.id"
                      :data-task-title="t.title"
                      :data-task-list="t.list_id"
                      @click="openSideTask(t)"
                    >
                      <span class="side-task-dot" :style="{ '--c': t.status_color }" />
                      <span class="side-task-name">{{ t.title }}</span>
                    </button>
                    <div v-if="!tasksOf(list.id).length" class="side-task-empty">Sin tareas</div>
                  </template>
                </div>
                <DocTree :space-id="space.id" :list="list.id" :base="62" @navigate="emit('navigate')" />
              </div>
              <div v-if="!listsOf(space, folder.id).length" class="muted small empty-lists in-folder">Carpeta vacía</div>
            </div>
          </div>
          <div
            v-for="list in listsOf(space, null)"
            :key="list.id"
            class="list-node"
            :class="{ collapsed: !isListExpanded(list.id) }"
          >
            <RouterLink
              :to="{ name: 'list', params: { listId: list.id } }"
              class="list-row"
              :class="{ active: route.name === 'list' && list.id === ws.listId, dragged: listDrag?.moved && listDrag.list.id === list.id }"
              :data-list-id="list.id"
              :data-list-name="list.name"
              title="Arrastra para moverla a otra carpeta o espacio"
              draggable="false"
              @pointerdown="onListPointerDown($event, list)"
              @click.capture="onListClick"
            >
              <button
                type="button"
                class="caret"
                :aria-label="isListExpanded(list.id) ? 'Plegar tareas' : 'Desplegar tareas'"
                :aria-expanded="isListExpanded(list.id)"
                @click.prevent.stop="toggleListTasks(list.id)"
                @pointerdown.stop
              >
                <ChevronDown :size="13" />
              </button>
              <FolderOpen v-if="isListExpanded(list.id)" :size="14" />
              <FolderKanban v-else :size="14" />
              <span class="name">{{ list.name }}</span>
              <span class="row-actions" @click.prevent.stop>
                <button class="icon-btn" title="Nuevo doc en esta lista" @click="addDoc(space, list)"><FilePlus :size="13" /></button>
                <button class="icon-btn" title="Guardar como plantilla" @click="saveListTemplate(list)"><LayoutTemplate :size="13" /></button>
                <button class="icon-btn" title="Renombrar" @click="renameList(list)"><Pencil :size="13" /></button>
                <button class="icon-btn danger" title="Eliminar" @click="removeList(list)"><Trash2 :size="13" /></button>
              </span>
            </RouterLink>
            <div v-if="isListExpanded(list.id)" class="list-tasks">
              <div v-if="loadingTasks[list.id] && !tasksOf(list.id).length" class="side-task-empty">Cargando…</div>
              <template v-else>
                <button
                  v-for="t in tasksOf(list.id)"
                  :key="t.id"
                  type="button"
                  class="side-task"
                  :class="{ done: t.is_done, active: openTaskId === t.id }"
                  :title="t.title"
                  :data-task-id="t.id"
                  :data-task-title="t.title"
                  :data-task-list="t.list_id"
                  @click="openSideTask(t)"
                >
                  <span class="side-task-dot" :style="{ '--c': t.status_color }" />
                  <span class="side-task-name">{{ t.title }}</span>
                </button>
                <div v-if="!tasksOf(list.id).length" class="side-task-empty">Sin tareas</div>
              </template>
            </div>
            <DocTree :space-id="space.id" :list="list.id" @navigate="emit('navigate')" />
          </div>
          <div v-if="!space.lists.length && !space.folders.length" class="muted small empty-lists">Sin listas</div>
          <DocTree :space-id="space.id" @navigate="emit('navigate')" />
        </div>
      </div>
      <div v-if="ws.loaded && !ws.tree.length" class="muted small empty-lists">Crea tu primer espacio con +</div>
    </nav>
    <div v-if="listDrag?.moved" class="list-ghost" :style="{ left: listDrag.x + 10 + 'px', top: listDrag.y + 6 + 'px' }">
      <FolderKanban :size="13" />{{ listDrag.list.name }}
    </div>

    <div class="side-footer">
      <SyncStatus />
      <button v-if="updateReady" class="side-btn side-update" @click="applyUpdate">
        <RefreshCw :size="15" /><span>Versión nueva: recargar</span>
      </button>
      <button v-else-if="canInstall" class="side-btn" title="Instalar Elyptia como app" @click="promptInstall">
        <Download :size="15" /><span>Instalar la app</span>
      </button>
      <div v-if="ws.timer" class="side-timer">
        <Timer :size="15" class="timer-icon" />
        <button class="side-timer-task" :title="ws.timer.task_title" @click="openTask(ws.timer.task_id)">
          {{ ws.timer.task_title }}
        </button>
        <span class="side-timer-clock">{{ fmtClock(elapsed) }}</span>
        <button class="icon-btn danger" title="Detener temporizador" @click="guard(() => ws.stopTimer())">
          <Square :size="13" fill="currentColor" />
        </button>
      </div>
      <RouterLink :to="{ name: 'settings' }" class="side-user" title="Ajustes" @click="emit('navigate')">
        <AvatarBadge :name="session.user?.name ?? '?'" color="var(--accent)" round />
        <span class="side-user-name">
          <strong>{{ session.user?.name }}</strong>
          <span class="muted small">@{{ session.user?.username }}</span>
        </span>
        <Settings :size="15" class="muted" />
      </RouterLink>
      <div class="side-footer-row">
        <PopoverMenu v-model:open="themeMenu" width="264px" align="left">
          <template #trigger="{ toggle }">
            <button
              class="side-btn"
              title="Cambiar tema"
              :aria-label="`Tema ${prefs.paletteInfo.label}, modo ${prefs.mode === 'dark' ? 'oscuro' : 'claro'}`"
              @click="toggle"
            >
              <component :is="themeIcon" :size="15" />
              <span>{{ prefs.paletteInfo.label }} · {{ prefs.mode === 'dark' ? 'oscuro' : 'claro' }}</span>
            </button>
          </template>
          <div class="menu-list theme-menu">
            <div class="ws-menu-label">Modo</div>
            <div class="theme-mode-row" role="group" aria-label="Modo claro u oscuro">
              <button
                type="button"
                class="theme-mode-btn"
                :class="{ active: prefs.mode === 'light' }"
                :aria-pressed="prefs.mode === 'light'"
                @click="prefs.setMode('light')"
              >
                <Sun :size="14" />Claro
              </button>
              <button
                type="button"
                class="theme-mode-btn"
                :class="{ active: prefs.mode === 'dark' }"
                :aria-pressed="prefs.mode === 'dark'"
                @click="prefs.setMode('dark')"
              >
                <Moon :size="14" />Oscuro
              </button>
            </div>
            <div class="ws-menu-label">Tema</div>
            <button
              v-for="t in THEMES"
              :key="t.id"
              type="button"
              class="menu-item theme-choice"
              :class="{ active: prefs.palette === t.id }"
              @click="choosePalette(t.id)"
            >
              <span class="theme-swatches" aria-hidden="true">
                <i v-for="c in t.swatches[prefs.mode].slice(0, 3)" :key="c" :style="{ background: c }" />
              </span>
              <span class="theme-choice-name">{{ t.label }}</span>
              <Check v-if="prefs.palette === t.id" :size="14" />
            </button>
          </div>
        </PopoverMenu>
        <PopoverMenu v-if="desktopWin" v-model:open="appMenu" class="app-menu-popover" width="272px" align="right">
          <template #trigger="{ toggle }">
            <button class="side-btn narrow" type="button" title="Menú de Elyptia" aria-label="Menú de Elyptia" @click="toggle">
              <Ellipsis :size="16" />
            </button>
          </template>
          <div class="menu-list desktop-menu">
            <div class="ws-menu-label">Elyptia</div>
            <button type="button" class="menu-item" @click="desktopAction('capture')">
              <Camera :size="14" />Captura rápida<kbd>Ctrl+Shift+Espacio</kbd>
            </button>
            <button type="button" class="menu-item" @click="desktopAction('change-server')">
              <Server :size="14" />Cambiar de servidor…
            </button>
            <button v-if="desktopMode === 'local'" type="button" class="menu-item" @click="desktopAction('move-data')">
              <Download :size="14" />Mover mis datos a un servidor…
            </button>
            <button type="button" class="menu-item" @click="desktopAction('reload')">
              <RefreshCw :size="14" />Recargar<kbd>Ctrl+R</kbd>
            </button>
            <div class="ws-menu-sep" />
            <button type="button" class="menu-item" :aria-pressed="!quitOnClose" @click="toggleKeepRunning">
              <Check :size="14" :class="{ invisible: quitOnClose }" />Seguir en segundo plano al cerrar
            </button>
            <div class="ws-menu-label">Icono de la bandeja</div>
            <div class="tray-options" role="group" aria-label="Icono de la bandeja">
              <button
                v-for="opt in (['auto', 'light', 'dark'] as const)"
                :key="opt"
                type="button"
                class="tray-option"
                :class="{ active: trayIcon === opt }"
                :aria-pressed="trayIcon === opt"
                @click="chooseTrayIcon(opt)"
              >
                <CircleDot v-if="trayIcon === opt" :size="12" />{{ opt === 'auto' ? 'Automático' : opt === 'light' ? 'Claro' : 'Oscuro' }}
              </button>
            </div>
            <div class="ws-menu-sep" />
            <button type="button" class="menu-item danger" @click="desktopAction('quit')">
              <Power :size="14" />Salir
            </button>
          </div>
        </PopoverMenu>
        <button v-if="!session.local" class="side-btn narrow" title="Cerrar sesión" @click="logout">
          <LogOut :size="15" />
        </button>
      </div>
    </div>
  </aside>
</template>
