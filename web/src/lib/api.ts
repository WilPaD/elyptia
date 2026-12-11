import type {
  AuthStatus,
  Comment,
  CreatedToken,
  List,
  NewTask,
  SessionInfo,
  Space,
  SpaceTree,
  Status,
  Task,
  TaskDetail,
  TaskFilter,
  TaskPatch,
  TokenInfo,
  User,
} from './types'

export const API_BASE = '/api/v1'

export class ApiError extends Error {
  constructor(
    public readonly status: number,
    message: string,
  ) {
    super(message)
    this.name = 'ApiError'
  }
}

let unauthorizedHandler: (() => void) | null = null

/** Se llama cuando la sesión caduca o se cierra en otro sitio (401 fuera de /auth). */
export function onUnauthorized(fn: () => void) {
  unauthorizedHandler = fn
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  const headers: Record<string, string> = {
    // Protección CSRF: el servidor rechaza cambios con cookie que no traigan esta cabecera.
    'X-Requested-With': 'orbita',
  }
  if (body !== undefined) headers['Content-Type'] = 'application/json'
  const res = await fetch(API_BASE + path, {
    method,
    headers,
    body: body === undefined ? undefined : JSON.stringify(body),
  })
  if (!res.ok) {
    let message = res.statusText || `Error ${res.status}`
    try {
      const data = (await res.json()) as { error?: string }
      if (data.error) message = data.error
    } catch {
      // respuesta sin cuerpo JSON
    }
    if (res.status === 401 && !path.startsWith('/auth/')) unauthorizedHandler?.()
    throw new ApiError(res.status, message)
  }
  return (res.status === 204 ? undefined : await res.json()) as T
}

export function toQuery(params: object): string {
  const q = new URLSearchParams()
  for (const [k, v] of Object.entries(params)) {
    if (v !== undefined && v !== null && v !== '') q.set(k, String(v))
  }
  const s = q.toString()
  return s ? `?${s}` : ''
}

export const api = {
  // Autenticación y cuenta
  authStatus: () => request<AuthStatus>('GET', '/auth/status'),
  setup: (body: { code: string; username: string; name: string; password: string }) =>
    request<User>('POST', '/auth/setup', body),
  login: (body: { username: string; password: string }) => request<User>('POST', '/auth/login', body),
  logout: () => request<void>('POST', '/auth/logout'),
  updateMe: (body: { name: string }) => request<User>('PATCH', '/auth/me', body),
  changePassword: (body: { current: string; new: string }) => request<void>('POST', '/auth/password', body),
  sessions: () => request<SessionInfo[]>('GET', '/auth/sessions'),
  deleteSession: (id: string) => request<void>('DELETE', `/auth/sessions/${id}`),
  logoutOthers: () => request<{ closed: number }>('DELETE', '/auth/sessions/others'),
  tokens: () => request<TokenInfo[]>('GET', '/tokens'),
  createToken: (name: string) => request<CreatedToken>('POST', '/tokens', { name }),
  revokeToken: (id: number) => request<void>('DELETE', `/tokens/${id}`),
  backupUrl: `${API_BASE}/backup`,

  // Datos
  revision: () => request<{ rev: number }>('GET', '/rev'),
  tree: () => request<SpaceTree[]>('GET', '/tree'),

  createSpace: (body: { name: string; color?: string }) => request<Space>('POST', '/spaces', body),
  updateSpace: (
    id: number,
    patch: { name?: string; color?: string; position?: number; agent_instructions?: string },
  ) => request<Space>('PATCH', `/spaces/${id}`, patch),
  deleteSpace: (id: number) => request<void>('DELETE', `/spaces/${id}`),

  createList: (body: { space_id: number; name: string }) => request<List>('POST', '/lists', body),
  updateList: (id: number, patch: { name?: string; position?: number; space_id?: number }) =>
    request<Omit<List, 'statuses'>>('PATCH', `/lists/${id}`, patch),
  deleteList: (id: number) => request<void>('DELETE', `/lists/${id}`),

  createStatus: (listId: number, body: { name: string; color?: string; is_done?: boolean }) =>
    request<Status>('POST', `/lists/${listId}/statuses`, body),
  updateStatus: (
    id: number,
    patch: { name?: string; color?: string; is_done?: boolean; position?: number },
  ) => request<Status>('PATCH', `/statuses/${id}`, patch),
  deleteStatus: (id: number) => request<void>('DELETE', `/statuses/${id}`),

  tasks: (filter: TaskFilter) => request<Task[]>('GET', `/tasks${toQuery(filter)}`),
  task: (id: number) => request<TaskDetail>('GET', `/tasks/${id}`),
  createTask: (body: NewTask) => request<Task>('POST', '/tasks', body),
  updateTask: (id: number, patch: TaskPatch) => request<Task>('PATCH', `/tasks/${id}`, patch),
  completeTask: (id: number) => request<Task>('POST', `/tasks/${id}/complete`),
  deleteTask: (id: number) => request<void>('DELETE', `/tasks/${id}`),

  addComment: (taskId: number, body: { body: string }) =>
    request<Comment>('POST', `/tasks/${taskId}/comments`, body),
}
