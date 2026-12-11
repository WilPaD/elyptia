import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { api } from '@/lib/api'
import { randomColor, statusForDone } from '@/lib/format'
import type { List, NewTask, SpaceTree, Status, Task, TaskPatch } from '@/lib/types'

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

  const current = computed(() => (listId.value === null ? null : findList(listId.value)))
  const firstListId = computed(() => tree.value.find((s) => s.lists.length)?.lists[0]?.id ?? null)

  function findList(id: number): { space: SpaceTree; list: List } | null {
    for (const space of tree.value) {
      const list = space.lists.find((l) => l.id === id)
      if (list) return { space, list }
    }
    return null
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

  async function refresh() {
    await loadTree()
    await loadTasks()
  }

  // ---------- Sincronización con cambios externos ----------

  let timer: ReturnType<typeof setTimeout> | undefined
  /** Cambia en cada inicio/parada: una consulta en curso de una "generación" vieja no reprograma. */
  let generation = 0

  /** Consulta el contador de cambios y recarga cuando otro cliente modifica datos. */
  function startSync(isBusy: () => boolean) {
    const gen = ++generation
    clearTimeout(timer)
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
      if (gen === generation) timer = setTimeout(tick, POLL_MS)
    }
    timer = setTimeout(tick, 0)
  }

  function stopSync() {
    generation++
    clearTimeout(timer)
  }

  /** Olvida todo (al cerrar sesión). */
  function reset() {
    stopSync()
    tree.value = []
    tasks.value = []
    loaded.value = false
    listId.value = null
    rev.value = null
    search.value = ''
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
  async function createList(name: string, spaceId?: number): Promise<List> {
    let sid = spaceId ?? tree.value[0]?.id
    if (sid === undefined) sid = (await api.createSpace({ name: 'Personal', color: randomColor() })).id
    const list = await api.createList({ space_id: sid, name })
    await loadTree()
    void settle()
    return list
  }

  async function renameSpace(id: number, name: string) {
    await api.updateSpace(id, { name })
    await mutated()
  }

  async function deleteSpace(id: number) {
    await api.deleteSpace(id)
    await mutated()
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
    current,
    firstListId,
    findList,
    loadTree,
    loadTasks,
    refresh,
    startSync,
    stopSync,
    reset,
    createSpace,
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
  }
})
