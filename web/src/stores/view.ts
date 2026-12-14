import { defineStore } from 'pinia'
import { computed, ref, watch } from 'vue'
import { api } from '@/lib/api'
import { localToday } from '@/lib/format'
import { fieldsForList } from '@/lib/types'
import type { SavedView, Task, ViewConfig, ViewKind } from '@/lib/types'
import { applyFilters, normalizeConfig, sameConfig, sortTasks, type Ctx } from '@/lib/viewEngine'
import { useSession } from './session'
import { useWorkspace } from './workspace'

/** Copia profunda (funciona también con objetos reactivos de Vue, que structuredClone rechaza). */
function clone<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T
}

function storageKey(listId: number, kind: ViewKind) {
  return `elyptia.viewcfg.${listId}.${kind}`
}

/** Vista activa de la lista abierta: tipo, vista guardada y configuración (filtros, orden…). */
export const useView = defineStore('view', () => {
  const ws = useWorkspace()
  const session = useSession()

  const kind = ref<ViewKind>('list')
  const savedId = ref<number | null>(null)
  const config = ref<ViewConfig>(normalizeConfig(undefined, 'list'))
  /** Configuración con la que se abrió (para saber si hay cambios sin guardar). */
  const baseline = ref<ViewConfig>(normalizeConfig(undefined, 'list'))
  let openedFor = ''

  const saved = computed<SavedView | null>(() => ws.views.find((v) => v.id === savedId.value) ?? null)
  const dirty = computed(() => saved.value !== null && !sameConfig(config.value, baseline.value))

  const ctx = computed<Ctx>(() => ({
    meId: session.user?.id ?? null,
    today: localToday(),
    statuses: ws.current?.list.statuses ?? [],
    fields: fieldsForList(ws.current?.space.fields ?? [], ws.current?.list),
    members: ws.current?.space.members ?? [],
  }))

  /** Tareas filtradas y ordenadas según la vista. */
  const tasks = computed<Task[]>(() => sortTasks(applyFilters(ws.tasks, config.value, ctx.value), config.value.sort))

  /** Abre una vista: guardada (por id) o la configuración local de ese tipo. */
  function open(listId: number, k: ViewKind, viewId: number | null) {
    const key = `${listId}:${k}:${viewId ?? ''}:${ws.views.map((v) => v.id).join(',')}`
    if (key === openedFor) return
    openedFor = key
    const view = viewId !== null ? ws.views.find((v) => v.id === viewId) : undefined
    if (view) {
      kind.value = view.kind
      savedId.value = view.id
      config.value = normalizeConfig(view.config, view.kind)
    } else {
      kind.value = k
      savedId.value = null
      let stored: Partial<ViewConfig> | undefined
      try {
        stored = JSON.parse(localStorage.getItem(storageKey(listId, k)) ?? 'null') ?? undefined
      } catch {
        stored = undefined
      }
      config.value = normalizeConfig(stored, k)
    }
    baseline.value = clone(config.value)
  }

  // La configuración sin vista guardada se recuerda en este dispositivo.
  watch(
    config,
    (c) => {
      if (savedId.value === null && ws.listId !== null) {
        localStorage.setItem(storageKey(ws.listId, kind.value), JSON.stringify(c))
      }
    },
    { deep: true },
  )

  function reset() {
    config.value = clone(baseline.value)
  }

  /** Guarda la configuración actual como vista nueva. */
  async function saveAs(name: string): Promise<SavedView | null> {
    if (ws.listId === null) return null
    const view = await api.createView(ws.listId, { name, kind: kind.value, config: config.value })
    await ws.loadViews()
    return view
  }

  /** Guarda los cambios en la vista abierta. */
  async function saveChanges() {
    if (!saved.value) return
    await api.updateView(saved.value.id, { config: config.value })
    baseline.value = clone(config.value)
    await ws.loadViews()
  }

  async function rename(id: number, name: string) {
    await api.updateView(id, { name })
    await ws.loadViews()
  }

  async function remove(id: number) {
    await api.deleteView(id)
    await ws.loadViews()
  }

  return { kind, savedId, config, baseline, saved, dirty, ctx, tasks, open, reset, saveAs, saveChanges, rename, remove }
})
