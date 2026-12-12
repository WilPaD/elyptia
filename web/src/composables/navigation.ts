import { computed, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'

/** `true` mientras se arrastra una tarjeta (pausa la recarga automática). */
export const dragging = ref(false)

/** Abrir y cerrar el modal de tarea mediante `?task=<id>` en la URL. */
export function useTaskNav() {
  const route = useRoute()
  const router = useRouter()

  const openTaskId = computed(() => {
    const raw = route.query.task
    const id = Number(Array.isArray(raw) ? raw[0] : raw)
    // Negativo: tarea creada sin conexión que aún no se ha sincronizado.
    return Number.isInteger(id) && id !== 0 ? id : null
  })

  function openTask(id: number) {
    void router.push({ query: { ...route.query, task: String(id) } })
  }

  function closeTask() {
    const { task: _task, ...rest } = route.query
    void router.replace({ query: rest })
  }

  function goToList(listId: number, view?: string) {
    void router.push({ name: 'list', params: { listId: String(listId), view } })
  }

  /** Abre una vista guardada (`?v=<id>`). */
  function goToSavedView(listId: number, viewId: number) {
    void router.push({ name: 'list', params: { listId: String(listId) }, query: { v: String(viewId) } })
  }

  return { openTaskId, openTask, closeTask, goToList, goToSavedView }
}
