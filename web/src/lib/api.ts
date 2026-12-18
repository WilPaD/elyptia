import type {
  Activity,
  PushDevice,
  ClickUpPreview,
  CsvReport,
  ImportJob,
  ImportReport,
  Invite,
  InviteInfo,
  NewToken,
  Automation,
  Dashboard,
  Doc,
  DocSummary,
  Reminder,
  SpaceStats,
  StatsQuery,
  Sprint,
  SprintReport,
  Template,
  UserSettings,
  Widget,
  AuthStatus,
  Comment,
  CreatedToken,
  CustomField,
  FieldKind,
  FieldOption,
  Folder,
  Member,
  Notification,
  SavedView,
  TimeEntry,
  ViewConfig,
  ViewKind,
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
  Workspace,
  WorkspaceMember,
  PermissionState,
  Group,
} from './types'

import { activeWorkspaceId } from './workspaceContext'

import {
  cacheGet,
  cachePut,
  claimFor,
  enqueue,
  flush,
  isCacheable,
  pointsToUnsent,
  queueable,
  realPath,
  syncState,
  withPending,
  type SendResult,
} from './offline'
import type { PendingOp } from './syncOverlay'
import { localDocName } from './ydocRegistry'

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

/** Cuerpo ya preparado (p. ej. un CSV) en lugar de JSON. */
class RawBody {
  constructor(
    readonly text: string,
    readonly type: string,
  ) {}
}

/** El servidor no responde: o no hay red, o un proxy dice que Elyptia no está. */
const UNAVAILABLE = [502, 503, 504]
const OFFLINE_MESSAGE = 'Sin conexión: podrás hacerlo cuando vuelva.'


/** Cabecera de contexto de workspace para las rutas de datos (no para cuenta/workspaces). */
function workspaceHeaders(path: string): Record<string, string> {
  const id = activeWorkspaceId()
  if (id === null) return {}
  if (/^\/(auth\/|workspaces|tokens|backup)/.test(path)) return {}
  return { 'X-Elyptia-Workspace': String(id) }
}

/** Sin conexión: lo guardado (con los cambios pendientes) o la cola. */
async function offline<T>(method: string, path: string, body: unknown): Promise<T> {
  syncState.online = false
  if (method === 'GET') {
    // `undefined`: no se guardó; `null` es una respuesta guardada (p. ej. ningún temporizador).
    const cached = await cacheGet<T>(path)
    if (cached !== undefined) {
      syncState.stale = true
      return (await withPending<T>(path, cached)) as T
    }
    const data = await withPending<T>(path, null)
    if (data !== null && data !== undefined) return data
    throw new ApiError(0, 'Sin conexión y sin datos guardados de esta pantalla.')
  }
  const label = queueable(method, path, body)
  if (!label) throw new ApiError(0, OFFLINE_MESSAGE)
  return (await enqueue(method as PendingOp['method'], path, body as Record<string, unknown> | undefined, label)) as T
}

async function request<T>(method: string, path: string, body?: unknown): Promise<T> {
  path = await realPath(path)
  const temp = await pointsToUnsent(path)
  // Lo creado sin conexión que aún no se envió solo existe en este dispositivo.
  if (temp && method === 'GET') {
    const detail = /\/-\d+$/.test(path.split('?')[0]!)
    const data = await withPending<T>(path, (detail ? null : []) as T | null)
    if (data !== null && data !== undefined) return data
    throw new ApiError(404, 'Todavía no se ha sincronizado: estará disponible al volver la conexión.')
  }
  // Con cambios en cola, los nuevos van detrás (para respetar el orden).
  if (method !== 'GET' && (temp || syncState.pending > 0) && queueable(method, path, body)) {
    const result = await offline<T>(method, path, body)
    scheduleFlush()
    return result
  }
  const headers: Record<string, string> = {
    // Protección CSRF: el servidor rechaza cambios con cookie que no traigan esta cabecera.
    'X-Requested-With': 'elyptia',
    ...workspaceHeaders(path),
  }
  const raw = body instanceof RawBody
  if (body !== undefined) headers['Content-Type'] = raw ? body.type : 'application/json'
  let res: Response
  try {
    res = await fetch(API_BASE + path, {
      method,
      headers,
      body: body === undefined ? undefined : raw ? body.text : JSON.stringify(body),
    })
  } catch {
    return offline<T>(method, path, body)
  }
  if (UNAVAILABLE.includes(res.status)) return offline<T>(method, path, body)
  if (!syncState.online) {
    syncState.online = true
    scheduleFlush()
  }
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
  let data = (res.status === 204 ? undefined : await res.json()) as T
  if (method === 'GET' && isCacheable(path)) {
    syncState.stale = false
    await cachePut(path, data)
    if (path === '/auth/status') await claimFor((data as AuthStatus).user?.id ?? null)
    data = ((await withPending<T>(path, data)) ?? data) as T
  }
  if (syncState.pending > 0) scheduleFlush()
  return data
}

// ---------- Sincronización de la cola ----------

let afterSync: (() => void) | null = null
/** Qué hacer tras enviar la cola (recargar los datos). */
export function onSynced(fn: () => void) {
  afterSync = fn
}

async function sendOp(op: PendingOp): Promise<SendResult> {
  // Un doc creado sin conexión se crea con lo escrito en el dispositivo (su historia Yjs).
  if (op.method === 'POST' && op.path === '/docs' && op.temp !== undefined) {
    const { localDocStateB64 } = await import('./ydocStore')
    const ystate = await localDocStateB64(localDocName(op.temp, null))
    if (ystate) op = { ...op, body: { ...op.body, ystate } }
  }
  const headers: Record<string, string> = {
    'X-Requested-With': 'elyptia',
    'X-Elyptia-Client-Time': String(op.at),
  }
  const wsId = op.workspaceId ?? activeWorkspaceId()
  if (wsId !== null && wsId !== undefined) headers['X-Elyptia-Workspace'] = String(wsId)
  if (op.body !== undefined) headers['Content-Type'] = 'application/json'
  if (op.key) headers['X-Elyptia-Idempotency-Key'] = op.key
  const res = await fetch(API_BASE + op.path, { method: op.method, headers, body: op.body === undefined ? undefined : JSON.stringify(op.body) })
  if (UNAVAILABLE.includes(res.status)) throw new Error('sin conexión')
  // Sesión caducada: no se pierde nada, se envía al volver a entrar.
  if (res.status === 401) {
    unauthorizedHandler?.()
    throw new Error('sesión caducada')
  }
  const json = res.status === 204 ? null : await res.json().catch(() => null)
  return { ok: res.ok, status: res.status, json, ignored: res.headers.get('x-elyptia-ignored') }
}

let flushTimer: ReturnType<typeof setTimeout> | undefined
function scheduleFlush() {
  clearTimeout(flushTimer)
  flushTimer = setTimeout(() => void syncNow(), 300)
}

/** Tras enviar una operación: lo escrito en un doc nuevo después de crearlo, también. */
async function afterSent(op: PendingOp, res: SendResult) {
  const id = (res.json as { id?: number } | null)?.id
  if (res.ok && op.method === 'POST' && op.path === '/docs' && op.temp !== undefined && typeof id === 'number') {
    const { adoptCreatedDoc } = await import('./ydocStore')
    await adoptCreatedDoc(localDocName(op.temp, null), id)
  }
}

let pushingDocs = false
/** Envía los docs editados sin conexión (sin abrirlos). */
async function syncDocs() {
  if (pushingDocs) return
  pushingDocs = true
  try {
    const { dirtyDocs } = await import('./ydocRegistry')
    if (!Object.keys(await dirtyDocs()).length) return
    const { pushPendingDocs } = await import('./ydocStore')
    syncState.notices.push(...(await pushPendingDocs()))
  } finally {
    pushingDocs = false
  }
}

/** Envía ahora los cambios pendientes. */
export async function syncNow() {
  const sent = await flush(sendOp, afterSent)
  if (sent) syncState.online = true
  if (syncState.pending === 0 && syncState.online) await syncDocs()
  if (sent) afterSync?.()
}

if (typeof window !== 'undefined') {
  window.addEventListener('online', () => void syncNow())
  // Reintentos mientras quede algo pendiente (cambios o docs editados sin conexión).
  setInterval(() => {
    void (async () => {
      const { dirtyDocs } = await import('./ydocRegistry')
      if (syncState.pending > 0 || Object.keys(await dirtyDocs()).length) void syncNow()
    })()
  }, 15_000)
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
  createToken: (body: NewToken) => request<CreatedToken>('POST', '/tokens', body),
  revokeToken: (id: number) => request<void>('DELETE', `/tokens/${id}`),
  backupUrl: `${API_BASE}/backup`,

  // Exportar e importar
  exportUrl: (format: 'json' | 'csv' | 'markdown', spaceId?: number | null) =>
    `${API_BASE}/export${toQuery({ format, space_id: spaceId ?? undefined, workspace_id: activeWorkspaceId() ?? undefined })}`,
  importJson: (data: unknown, dryRun: boolean) => request<ImportReport>('POST', `/import${toQuery({ dry_run: dryRun || undefined })}`, data),
  importCsv: (text: string, opts: { space_id: number; list_id?: number | null; dry_run: boolean }) =>
    request<CsvReport>(
      'POST',
      `/import/csv${toQuery({ space_id: opts.space_id, list_id: opts.list_id ?? undefined, dry_run: opts.dry_run || undefined })}`,
      new RawBody(text, 'text/csv; charset=utf-8'),
    ),
  clickupPreview: (token: string) => request<ClickUpPreview>('POST', '/import/clickup/preview', { token }),
  clickupImport: (body: { token: string; team_id: string; space_ids: string[]; include_comments: boolean; include_docs: boolean }) =>
    request<{ job_id: string }>('POST', '/import/clickup', body),
  importJob: (id: string) => request<ImportJob>('GET', `/import/jobs/${id}`),

  // Workspaces
  workspaces: () => request<Workspace[]>('GET', '/workspaces'),
  createWorkspace: (body: { name: string; color?: string }) => request<Workspace>('POST', '/workspaces', body),
  updateWorkspace: (id: number, patch: { name?: string; color?: string }) =>
    request<Workspace>('PATCH', `/workspaces/${id}`, patch),
  deleteWorkspace: (id: number) => request<void>('DELETE', `/workspaces/${id}`),
  workspaceMembers: (id: number) => request<WorkspaceMember[]>('GET', `/workspaces/${id}/members`),
  addWorkspaceMember: (
    id: number,
    body: { username: string; role?: string; all_spaces?: boolean; space_ids?: number[] },
  ) => request<WorkspaceMember>('POST', `/workspaces/${id}/members`, body),
  updateWorkspaceMember: (
    id: number,
    userId: number,
    body: { role?: string; all_spaces?: boolean; space_ids?: number[] },
  ) => request<WorkspaceMember>('PATCH', `/workspaces/${id}/members/${userId}`, body),
  removeWorkspaceMember: (id: number, userId: number) =>
    request<void>('DELETE', `/workspaces/${id}/members/${userId}`),
  workspaceInvites: (id: number) => request<Invite[]>('GET', `/workspaces/${id}/invites`),
  createWorkspaceInvite: (
    id: number,
    body: { role?: string; days?: number; person_id?: number; all_spaces?: boolean; space_ids?: number[] },
  ) => request<Invite & { token: string }>('POST', `/workspaces/${id}/invites`, body),
  workspacePermissions: (id: number) => request<PermissionState[]>('GET', `/workspaces/${id}/permissions`),
  setWorkspacePermission: (
    id: number,
    permission: string,
    body: { all_members: boolean; member_ids: number[]; group_ids: number[] },
  ) => request<PermissionState>('PUT', `/workspaces/${id}/permissions/${encodeURIComponent(permission)}`, body),
  workspaceGroups: (id: number) => request<Group[]>('GET', `/workspaces/${id}/groups`),
  createGroup: (id: number, body: { name: string; member_ids: number[] }) =>
    request<Group>('POST', `/workspaces/${id}/groups`, body),
  updateGroup: (id: number, groupId: number, patch: { name?: string; member_ids?: number[] }) =>
    request<Group>('PATCH', `/workspaces/${id}/groups/${groupId}`, patch),
  deleteGroup: (id: number, groupId: number) => request<void>('DELETE', `/workspaces/${id}/groups/${groupId}`),

  // Datos
  revision: () => request<{ rev: number }>('GET', '/rev'),
  tree: () => request<SpaceTree[]>('GET', '/tree'),

  createSpace: (body: { name: string; color?: string }) => request<Space>('POST', '/spaces', body),
  updateSpace: (
    id: number,
    patch: { name?: string; color?: string; position?: number; agent_instructions?: string },
  ) => request<Space>('PATCH', `/spaces/${id}`, patch),
  deleteSpace: (id: number) => request<void>('DELETE', `/spaces/${id}`),

  createList: (body: { space_id: number; name: string; folder_id?: number | null }) =>
    request<List>('POST', '/lists', body),
  updateList: (
    id: number,
    patch: { name?: string; position?: number; space_id?: number; folder_id?: number | null },
  ) =>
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
  updateComment: (taskId: number, commentId: number, body: { body: string }) =>
    request<Comment>('PATCH', `/tasks/${taskId}/comments/${commentId}`, body),
  deleteComment: (taskId: number, commentId: number) =>
    request<void>('DELETE', `/tasks/${taskId}/comments/${commentId}`),

  // Carpetas
  createFolder: (body: { space_id: number; name: string }) => request<Folder>('POST', '/folders', body),
  updateFolder: (id: number, patch: { name?: string; position?: number }) =>
    request<Folder>('PATCH', `/folders/${id}`, patch),
  deleteFolder: (id: number) => request<void>('DELETE', `/folders/${id}`),

  // Miembros y campos
  members: (spaceId: number) => request<Member[]>('GET', `/spaces/${spaceId}/members`),
  addMember: (spaceId: number, body: { username: string; role?: string }) => request<Member>('POST', `/spaces/${spaceId}/members`, body),
  setMemberRole: (spaceId: number, userId: number, role: string) => request<void>('PATCH', `/spaces/${spaceId}/members/${userId}`, { role }),
  removeMember: (spaceId: number, userId: number) => request<void>('DELETE', `/spaces/${spaceId}/members/${userId}`),
  invites: (spaceId: number) => request<Invite[]>('GET', `/spaces/${spaceId}/invites`),
  createInvite: (spaceId: number, body: { role?: string; days?: number; person_id?: number }) =>
    request<Invite & { token: string }>('POST', `/spaces/${spaceId}/invites`, body),
  revokeInvite: (id: number) => request<void>('DELETE', `/invites/${id}`),
  inviteInfo: (token: string) => request<InviteInfo>('GET', `/invites/${encodeURIComponent(token)}`),
  acceptInvite: (token: string, body: { username?: string; name?: string; password?: string } = {}) =>
    request<{ workspace_id: number; space_id: number | null; user: User }>(
      'POST',
      `/invites/${encodeURIComponent(token)}/accept`,
      body,
    ),
  createField: (spaceId: number, body: { name: string; kind: FieldKind; options?: Partial<FieldOption>[]; list_id?: number | null; folder_id?: number | null }) =>
    request<CustomField>('POST', `/spaces/${spaceId}/fields`, body),
  updateField: (id: number, patch: { name?: string; options?: Partial<FieldOption>[]; position?: number }) =>
    request<CustomField>('PATCH', `/fields/${id}`, patch),
  deleteField: (id: number) => request<void>('DELETE', `/fields/${id}`),

  // Dependencias
  listDependencies: (listId: number) =>
    request<{ task_id: number; depends_on: number }[]>('GET', `/lists/${listId}/dependencies`),
  addDependency: (taskId: number, dependsOn: number) =>
    request<TaskDetail>('POST', `/tasks/${taskId}/dependencies`, { depends_on: dependsOn }),
  removeDependency: (taskId: number, dependsOn: number) =>
    request<TaskDetail>('DELETE', `/tasks/${taskId}/dependencies/${dependsOn}`),
  activity: (taskId: number) => request<Activity[]>('GET', `/tasks/${taskId}/activity`),

  // Tiempo
  startTimer: (taskId: number) => request<TimeEntry>('POST', `/tasks/${taskId}/timer`),
  stopTimer: () => request<TimeEntry | null>('POST', '/timer/stop'),
  runningTimer: () => request<TimeEntry | null>('GET', '/timer'),
  addTime: (taskId: number, body: { minutes: number; note?: string; started_at?: string }) =>
    request<TimeEntry>('POST', `/tasks/${taskId}/time`, body),
  deleteTime: (id: number) => request<void>('DELETE', `/time/${id}`),

  // Bandeja
  inbox: (unread = false, limit = 100) => request<Notification[]>('GET', `/inbox${toQuery({ unread, limit })}`),
  inboxCount: () => request<{ unread: number }>('GET', '/inbox/count'),
  markRead: (ids?: number[]) => request<{ marked: number }>('POST', '/inbox/read', { ids }),

  // Vistas guardadas
  views: (listId: number) => request<SavedView[]>('GET', `/lists/${listId}/views`),
  createView: (listId: number, body: { name: string; kind: ViewKind; config: Partial<ViewConfig> }) =>
    request<SavedView>('POST', `/lists/${listId}/views`, body),
  updateView: (id: number, patch: { name?: string; kind?: ViewKind; config?: Partial<ViewConfig> }) =>
    request<SavedView>('PATCH', `/views/${id}`, patch),
  deleteView: (id: number) => request<void>('DELETE', `/views/${id}`),

  // Docs
  docs: (spaceId?: number, q?: string) => request<DocSummary[]>('GET', `/docs${toQuery({ space_id: spaceId, q })}`),
  doc: (id: number) => request<Doc>('GET', `/docs/${id}`),
  createDoc: (body: { space_id: number; title: string; markdown?: string; parent_id?: number | null; list_id?: number | null }) =>
    request<Doc>('POST', '/docs', body),
  updateDoc: (id: number, patch: { title?: string; content?: unknown; position?: number; parent_id?: number | null; list_id?: number | null }) =>
    request<Doc>('PATCH', `/docs/${id}`, patch),
  deleteDoc: (id: number) => request<void>('DELETE', `/docs/${id}`),

  // Sprints
  sprints: (spaceId: number) => request<Sprint[]>('GET', `/spaces/${spaceId}/sprints`),
  createSprint: (spaceId: number, body: { name: string; start_date: string; end_date: string; goal?: string }) =>
    request<Sprint>('POST', `/spaces/${spaceId}/sprints`, body),
  updateSprint: (id: number, patch: Partial<Omit<Sprint, 'id' | 'space_id'>>) => request<Sprint>('PATCH', `/sprints/${id}`, patch),
  deleteSprint: (id: number) => request<void>('DELETE', `/sprints/${id}`),
  sprintReport: (id: number) => request<SprintReport>('GET', `/sprints/${id}/report`),

  // Automatizaciones
  automations: (spaceId: number) => request<Automation[]>('GET', `/spaces/${spaceId}/automations`),
  createAutomation: (spaceId: number, body: Omit<Automation, 'id' | 'space_id' | 'run_count' | 'last_run_at' | 'last_error'>) =>
    request<Automation>('POST', `/spaces/${spaceId}/automations`, body),
  updateAutomation: (id: number, patch: Partial<Automation>) => request<Automation>('PATCH', `/automations/${id}`, patch),
  deleteAutomation: (id: number) => request<void>('DELETE', `/automations/${id}`),

  // Recordatorios y ajustes
  addReminder: (taskId: number, body: { remind_at?: string; before_days?: number; at_time?: string; note?: string }) =>
    request<Reminder>('POST', `/tasks/${taskId}/reminders`, body),
  deleteReminder: (id: number) => request<void>('DELETE', `/reminders/${id}`),
  settings: () => request<UserSettings>('GET', '/settings'),
  updateSettings: (patch: Partial<Record<keyof UserSettings, unknown>>) => request<UserSettings>('PATCH', '/settings', patch),
  testNotification: () => request<{ ok: boolean; errors: string[]; push_devices: number }>('POST', '/settings/test-notification'),
  pushKey: () => request<{ public_key: string }>('GET', '/push/key'),
  pushDevices: () => request<PushDevice[]>('GET', '/push/subscriptions'),
  addPushSubscription: (sub: PushSubscriptionJSON) => request<PushDevice>('POST', '/push/subscriptions', sub),
  removePushSubscription: (endpoint: string) => request<void>('DELETE', '/push/subscriptions', { endpoint }),
  removePushDevice: (id: number) => request<void>('DELETE', `/push/subscriptions/${id}`),

  // Plantillas
  templates: (spaceId: number) => request<Template[]>('GET', `/spaces/${spaceId}/templates`),
  saveTaskTemplate: (taskId: number, name: string) => request<Template>('POST', `/tasks/${taskId}/template`, { name }),
  saveListTemplate: (listId: number, name: string) => request<Template>('POST', `/lists/${listId}/template`, { name }),
  applyTemplate: (id: number, body: { list_id?: number; space_id?: number; folder_id?: number | null; name?: string }) =>
    request<Task | List>('POST', `/templates/${id}/apply`, body),
  deleteTemplate: (id: number) => request<void>('DELETE', `/templates/${id}`),

  // Paneles
  dashboards: (spaceId: number) => request<Dashboard[]>('GET', `/spaces/${spaceId}/dashboards`),
  createDashboard: (spaceId: number, body: { name: string; widgets: Widget[] }) =>
    request<Dashboard>('POST', `/spaces/${spaceId}/dashboards`, body),
  updateDashboard: (id: number, patch: { name?: string; widgets?: Widget[] }) => request<Dashboard>('PATCH', `/dashboards/${id}`, patch),
  deleteDashboard: (id: number) => request<void>('DELETE', `/dashboards/${id}`),
  stats: (spaceId: number, q: StatsQuery = {}) => request<SpaceStats>('GET', `/spaces/${spaceId}/stats${toQuery(q)}`),
}
