import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { api } from '@/lib/api'
import { randomColor, statusForDone } from '@/lib/format'
import type { DocSummary, Folder, List, NewTask, SavedView, SpaceTree, Status, Task, TaskPatch, TimeEntry, Workspace } from '@/lib/types'
import { setActiveWorkspaceId } from '@/lib/workspaceContext'

const POLL_MS = 2000

/** Datos del espacio de trabajo: árbol de espacios/listas y tareas de la lista abierta. */
export const useWorkspace = defineStore('workspace', () => {
  const tree = ref<SpaceTree[]>([])
  const loaded = ref(false)
  const listId = ref<number | null>(null)
  const tasks = ref<Task[]>([])
  const search = ref('')
  const rev = ref<number | null>(null)
  /** Aumenta cuando llegan cambios de fuera (otra ventana, un agente MCP). */
  const remoteTick = ref(0)
  /** Vistas guardadas de la lista abierta. */
  const views = ref<SavedView[]>([])
  /** Temporizador en marcha del usuario. */
  const timer = ref<TimeEntry | null>(null)
  /** Notificaciones sin leer. */
  const unread = ref(0)
  /** Docs de todos los espacios (para la barra lateral). */
  const docs = ref<DocSummary[]>([])
  /** Workspaces del usuario y el seleccionado en este dispositivo. */
  const workspaces = ref<Workspace[]>([])
  const workspaceId = ref<number | null>(null)
  const activeWorkspace = computed(() => workspaces.value.find((w) => w.id === workspaceId.value) ?? null)
  let busyCheck: (() => boolean) | null = null
  /** Workspace que se debe seleccionar en la próxima carga (p. ej. al aceptar una invitación). */
  let desiredWorkspace: number | null = null

  const current = computed(() => (listId.value === null ? null : findList(listId.value)))
  const firstListId = computed(() => tree.value.find((s) => s.lists.length)?.lists[0]?.id ?? null)

  function findList(id: number): { space: SpaceTree; list: List; folder: Folder | null } | null {
    for (const space of tree.value) {
      const list = space.lists.find((l) => l.id === id)
      if (list) return { space, list, folder: space.folders.find((f) => f.id === list.folder_id) ?? null }
    }
    return null
  }

  function findSpace(id: number): SpaceTree | null {
    return tree.value.find((s) => s.id === id) ?? null
  }

  async function loadTree() {
    tree.value = await api.tree()
    loaded.value = true
  }

  async function loadTasks() {
    const id = listId.value
    if (id === null || !findList(id)) {
      tasks.value = []
      return
    }
    const q = search.value.trim()
    // Al buscar se incluyen subtareas; si no, solo tareas principales.
    tasks.value = await api.tasks({ list_id: id, top_level: !q, q: q || undefined })
  }

  async function loadViews() {
    views.value = listId.value !== null && findList(listId.value) ? await api.views(listId.value) : []
  }

  async function loadTimer() {
    timer.value = await api.runningTimer()
  }

  async function loadUnread() {
    unread.value = (await api.inboxCount()).unread
  }

  async function loadDocs() {
    docs.value = await api.docs()
  }

  /** Docs de un sitio: de primer nivel del espacio (`list` null), de una lista o subpáginas de un doc. */
  function docsIn(spaceId: number, where: { list?: number | null; parent?: number | null }): DocSummary[] {
    return docs.value.filter((d) =>
      d.space_id === spaceId && (where.parent !== undefined && where.parent !== null ? d.parent_id === where.parent : !d.parent_id && (d.list_id ?? null) === (where.list ?? null)),
    )
  }

  function docsOf(spaceId: number): DocSummary[] {
    return docs.value.filter((d) => d.space_id === spaceId)
  }

  /** Crea un doc: en el espacio, en una lista o como subpágina de otro. */
  async function createDoc(spaceId: number, title: string, place: { parent_id?: number | null; list_id?: number | null } = {}) {
    const doc = await api.createDoc({ space_id: spaceId, title, ...place })
    await loadDocs()
    void settle()
    return doc
  }

  async function deleteDoc(id: number) {
    await api.deleteDoc(id)
    await loadDocs()
    void settle()
  }

  async function refresh() {
    await loadTree()
    await Promise.all([loadTasks(), loadViews(), loadTimer(), loadUnread(), loadDocs()])
  }

  // ---------- Sincronización con cambios externos ----------

  let pollTimer: ReturnType<typeof setTimeout> | undefined
  /** Cambia en cada inicio/parada: una consulta en curso de una "generación" vieja no reprograma. */
  let generation = 0

  /** Consulta el contador de cambios y recarga cuando otro cliente modifica datos. */
  function startSync(isBusy: () => boolean) {
    busyCheck = isBusy
    const gen = ++generation
    clearTimeout(pollTimer)
    const tick = async () => {
      if (gen !== generation) return
      try {
        const { rev: r } = await api.revision()
        if (gen !== generation) return
        if (rev.value === null) rev.value = r
        else if (r !== rev.value && !isBusy()) {
          await refresh()
          rev.value = r
          remoteTick.value++
        }
      } catch {
        // servidor no disponible: se reintenta
      }
      if (gen === generation) pollTimer = setTimeout(tick, POLL_MS)
    }
    pollTimer = setTimeout(tick, 0)
  }

  function stopSync() {
    generation++
    clearTimeout(pollTimer)
  }

  function clearData() {
    tree.value = []
    tasks.value = []
    views.value = []
    timer.value = null
    unread.value = 0
    docs.value = []
    loaded.value = false
    listId.value = null
    rev.value = null
    search.value = ''
  }

  /** Olvida todo (al cerrar sesión). */
  function reset() {
    stopSync()
    clearData()
    workspaces.value = []
    workspaceId.value = null
    desiredWorkspace = null
    setActiveWorkspaceId(null)
  }

  function preferWorkspace(id: number | null) {
    desiredWorkspace = id
  }

  /** ¿Tiene el usuario actual este permiso efectivo en el workspace activo? */
  function can(permission: string): boolean {
    const w = activeWorkspace.value
    if (!w) return false
    if (w.permissions) return w.permissions.includes(permission)
    return w.role === 'owner' || w.role === 'admin'
  }

  const savedKey = (userId: number) => `elyptia.workspace.${userId}`

  function saveWorkspace(userId: number, id: number | null) {
    if (id === null) localStorage.removeItem(savedKey(userId))
    else localStorage.setItem(savedKey(userId), JSON.stringify(id))
  }

  /** Carga los workspaces del usuario y elige el guardado en este dispositivo (o el primero). */
  async function loadWorkspaces(userId: number) {
    workspaces.value = await api.workspaces()
    let saved: number | null = null
    try {
      saved = JSON.parse(localStorage.getItem(savedKey(userId)) ?? 'null') as number | null
    } catch {
      saved = null
    }
    const preferred = desiredWorkspace
    desiredWorkspace = null
    const chosen =
      workspaces.value.find((w) => w.id === preferred) ??
      workspaces.value.find((w) => w.id === saved) ??
      workspaces.value[0] ??
      null
    workspaceId.value = chosen?.id ?? null
    setActiveWorkspaceId(workspaceId.value)
    if (chosen) saveWorkspace(userId, chosen.id)
  }

  /** Entra en un workspace tras aceptar una invitación (aunque sea el que ya estaba abierto). */
  async function enterWorkspace(id: number, userId: number): Promise<boolean> {
    workspaces.value = await api.workspaces()
    if (!workspaces.value.some((w) => w.id === id)) return false
    if (workspaceId.value === id) {
      setActiveWorkspaceId(id)
      saveWorkspace(userId, id)
      await loadWorkspaceData()
      return true
    }
    return switchWorkspace(id, userId)
  }

  async function loadWorkspaceData() {
    await loadTree()
    await Promise.all([loadTimer(), loadUnread(), loadDocs()])
  }

  /** Al entrar: carga workspaces, selecciona el activo y arranca la sincronización. */
  async function initialize(userId: number, isBusy: () => boolean) {
    stopSync()
    clearData()
    busyCheck = isBusy
    await loadWorkspaces(userId)
    await loadWorkspaceData()
    startSync(isBusy)
  }

  /** Cambia de workspace: limpia todo el estado y recarga solo los datos del nuevo. */
  async function switchWorkspace(id: number, userId: number) {
    if (id === workspaceId.value) return true
    stopSync()
    clearData()
    workspaceId.value = id
    setActiveWorkspaceId(id)
    saveWorkspace(userId, id)
    await loadWorkspaceData()
    startSync(busyCheck ?? (() => false))
    return true
  }

  async function createWorkspace(name: string, userId: number): Promise<Workspace> {
    const ws = await api.createWorkspace({ name, color: randomColor() })
    workspaces.value = [...workspaces.value, ws]
    await switchWorkspace(ws.id, userId)
    return ws
  }

  async function editWorkspace(id: number, patch: { name?: string; color?: string }) {
    const ws = await api.updateWorkspace(id, patch)
    workspaces.value = workspaces.value.map((w) => (w.id === id ? ws : w))
    return ws
  }

  async function renameWorkspace(id: number, name: string) {
    return editWorkspace(id, { name })
  }

  /** Tras un cambio propio: actualiza el contador para no recargar dos veces. */
  async function settle() {
    try {
      rev.value = (await api.revision()).rev
    } catch {
      // se reintenta en el próximo sondeo
    }
  }

  // ---------- Espacios y listas ----------

  async function createSpace(name: string): Promise<List> {
    const space = await api.createSpace({ name, color: randomColor() })
    const list = await api.createList({ space_id: space.id, name: 'Tareas' })
    await loadTree()
    void settle()
    return list
  }

  /** Crea una lista; sin espacio, usa el primero (o crea "Personal"). */
  async function createList(name: string, spaceId?: number, folderId?: number | null): Promise<List> {
    let sid = spaceId ?? tree.value[0]?.id
    if (sid === undefined) sid = (await api.createSpace({ name: 'Personal', color: randomColor() })).id
    const list = await api.createList({ space_id: sid, name, folder_id: folderId ?? null })
    await loadTree()
    void settle()
    return list
  }

  async function renameSpace(id: number, name: string) {
    await api.updateSpace(id, { name })
    await mutated()
  }

  /** Edita un espacio (nombre/color/instrucciones) y recarga el árbol. */
  async function editSpace(id: number, patch: { name?: string; color?: string; agent_instructions?: string }) {
    const space = await api.updateSpace(id, patch)
    await mutated()
    return space
  }

  async function deleteSpace(id: number) {
    await api.deleteSpace(id)
    await mutated()
  }

  async function createFolder(spaceId: number, name: string): Promise<Folder> {
    const folder = await api.createFolder({ space_id: spaceId, name })
    await mutated()
    return folder
  }

  async function renameFolder(id: number, name: string) {
    await api.updateFolder(id, { name })
    await mutated()
  }

  async function deleteFolder(id: number) {
    await api.deleteFolder(id)
    await mutated()
  }

  /** Mueve una lista a una carpeta (o fuera de ellas), en su espacio o en otro. */
  async function moveList(id: number, folderId: number | null, spaceId?: number) {
    await api.updateList(id, { folder_id: folderId, ...(spaceId !== undefined ? { space_id: spaceId } : {}) })
    await mutated()
  }

  // ---------- Tiempo ----------

  async function startTimer(taskId: number) {
    timer.value = await api.startTimer(taskId)
    await tasksChanged()
  }

  async function stopTimer() {
    await api.stopTimer()
    timer.value = null
    await tasksChanged()
  }

  async function renameList(id: number, name: string) {
    await api.updateList(id, { name })
    await mutated()
  }

  async function deleteList(id: number) {
    await api.deleteList(id)
    await mutated()
  }

  // ---------- Estados ----------

  async function createStatus(name: string) {
    if (listId.value === null) return
    await api.createStatus(listId.value, { name, color: randomColor() })
    await mutated()
  }

  async function renameStatus(id: number, name: string) {
    await api.updateStatus(id, { name })
    await mutated()
  }

  async function deleteStatus(id: number) {
    await api.deleteStatus(id)
    await mutated()
  }

  // ---------- Tareas ----------

  async function createTask(body: NewTask): Promise<Task> {
    const task = await api.createTask(body)
    await tasksChanged()
    return task
  }

  async function updateTask(id: number, patch: TaskPatch): Promise<Task> {
    const task = await api.updateTask(id, patch)
    await tasksChanged()
    return task
  }

  async function toggleDone(task: Pick<Task, 'id' | 'is_done'>, statuses: Status[]) {
    const target = statusForDone(statuses, !task.is_done)
    if (target) await updateTask(task.id, { status_id: target.id })
  }

  /** Mueve una tarea en el tablero (actualización optimista). */
  async function moveTask(id: number, statusId: number, position: number) {
    const t = tasks.value.find((x) => x.id === id)
    if (t) {
      t.status_id = statusId
      t.position = position
    }
    try {
      await api.updateTask(id, { status_id: statusId, position })
    } finally {
      await tasksChanged()
    }
  }

  async function deleteTask(id: number) {
    await api.deleteTask(id)
    await tasksChanged()
  }

  async function addComment(taskId: number, body: string) {
    await api.addComment(taskId, { body })
    void settle()
  }

  async function editComment(taskId: number, commentId: number, body: string) {
    const c = await api.updateComment(taskId, commentId, { body })
    void settle()
    return c
  }

  async function deleteComment(taskId: number, commentId: number) {
    await api.deleteComment(taskId, commentId)
    void settle()
  }

  async function mutated() {
    await refresh()
    void settle()
  }

  async function tasksChanged() {
    await loadTasks()
    void settle()
  }

  return {
    tree,
    loaded,
    listId,
    tasks,
    search,
    remoteTick,
    views,
    timer,
    unread,
    docs,
    workspaces,
    workspaceId,
    activeWorkspace,
    docsOf,
    docsIn,
    loadDocs,
    createDoc,
    deleteDoc,
    settle,
    current,
    firstListId,
    findList,
    findSpace,
    loadViews,
    loadTimer,
    loadUnread,
    createFolder,
    renameFolder,
    deleteFolder,
    moveList,
    startTimer,
    stopTimer,
    loadTree,
    loadTasks,
    refresh,
    startSync,
    stopSync,
    reset,
    initialize,
    switchWorkspace,
    enterWorkspace,
    preferWorkspace,
    can,
    createWorkspace,
    editWorkspace,
    renameWorkspace,
    createSpace,
    editSpace,
    createList,
    renameSpace,
    deleteSpace,
    renameList,
    deleteList,
    createStatus,
    renameStatus,
    deleteStatus,
    createTask,
    updateTask,
    toggleDone,
    moveTask,
    deleteTask,
    addComment,
    editComment,
    deleteComment,
  }
})
