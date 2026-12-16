// Workspace activo en este dispositivo. Lo usa la API para enviar la cabecera
// `X-Elyptia-Workspace` y la capa sin conexión para separar caché y colas por workspace.

let current: number | null = null

export function activeWorkspaceId(): number | null {
  return current
}

export function setActiveWorkspaceId(id: number | null) {
  current = id
}
