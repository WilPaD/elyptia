// Con conexión, se guarda en el dispositivo lo necesario para trabajar sin ella: las tareas de
// todas las listas, sus vistas, los docs (con su estado para editarlos) y lo de cada espacio
// (sprints, paneles, automatizaciones, plantillas). Despacio y como mucho cada 10 minutos.

import { api } from './api'
import { syncState } from './offline'
import { activeWorkspaceId } from './workspaceContext'
import type { DocSummary, SpaceTree } from './types'

const EVERY = 10 * 60_000
const lastByWorkspace = new Map<number | null, number>()
let running = false

const pause = () => new Promise((r) => setTimeout(r, 50))

export async function prefetchForOffline(tree: SpaceTree[], docs: DocSummary[]) {
  const ws = activeWorkspaceId()
  if (running || Date.now() - (lastByWorkspace.get(ws) ?? 0) < EVERY || !navigator.onLine || !syncState.online || syncState.pending > 0) return
  running = true
  lastByWorkspace.set(ws, Date.now())
  const quiet = async (fn: () => Promise<unknown>) => {
    // Si se corta la conexión a medias, se deja para la próxima.
    if (!syncState.online) throw new Error('sin conexión')
    await fn().catch(() => undefined)
    await pause()
  }
  try {
    for (const s of tree.filter((x) => x.id > 0)) {
      for (const l of s.lists.filter((x) => x.id > 0)) {
        await quiet(() => api.tasks({ list_id: l.id, top_level: true }))
        await quiet(() => api.views(l.id))
      }
      await quiet(() => api.sprints(s.id))
      await quiet(() => api.dashboards(s.id))
      await quiet(() => api.automations(s.id))
      await quiet(() => api.templates(s.id))
    }
    for (const d of docs.filter((x) => x.id > 0)) await quiet(() => api.doc(d.id))
  } catch {
    lastByWorkspace.set(ws, 0)
  } finally {
    running = false
  }
}
