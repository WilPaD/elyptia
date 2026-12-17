// Workspace activo en este dispositivo. Lo usa la API para enviar la cabecera
// `X-Elyptia-Workspace` y la capa sin conexión para separar caché y colas por workspace.

let current: number | null = null

export function activeWorkspaceId(): number | null {
  return current
}

export function setActiveWorkspaceId(id: number | null) {
  current = id
}

/** Recupera el último workspace guardado de este usuario (antes de montar rutas al recargar). */
export function restoreActiveWorkspace(userId: number) {
  try {
    const raw = localStorage.getItem(`elyptia.workspace.${userId}`)
    const id = raw === null ? null : Number(JSON.parse(raw))
    current = id !== null && Number.isInteger(id) && id > 0 ? id : null
  } catch {
    current = null
  }
}
