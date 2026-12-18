// Tipos de la API v1 (reflejan crates/core/src/models.rs).

// ---------- Usuarios ----------

export interface User {
  id: number
  username: string
  name: string
  is_admin: boolean
  created_at: string
}

export interface AuthStatus {
  needs_setup: boolean
  /** App de escritorio en modo "en este equipo": sin contraseña ni cierre de sesión. */
  local: boolean
  user: User | null
}

export interface SessionInfo {
  id: string
  user_agent: string
  created_at: string
  last_seen_at: string
  current: boolean
}

export interface TokenInfo {
  id: number
  name: string
  prefix: string
  created_at: string
  last_used_at: string | null
  last_used_ip: string | null
  last_used_agent: string | null
  read_only: boolean
  /** Espacios permitidos; `null` = todos. */
  space_ids: number[] | null
  expires_at: string | null
}

export interface NewToken {
  name: string
  read_only?: boolean
  space_ids?: number[] | null
  expires_in_days?: number | null
}

export interface CreatedToken extends TokenInfo {
  secret: string
}

export type Role = 'owner' | 'editor'
export type WorkspaceRole = 'owner' | 'admin' | 'member'

// ---------- Datos ----------

export interface Workspace {
  id: number
  name: string
  color: string
  created_at: string
  role: WorkspaceRole
  /** Permisos efectivos del usuario en este workspace. */
  permissions?: string[]
}

export interface PermissionState {
  permission: string
  label: string
  description: string
  grantable: boolean
  all_members: boolean
  member_ids: number[]
  group_ids: number[]
}

export interface Group {
  id: number
  workspace_id: number
  name: string
  created_at: string
  members: UserRef[]
}

export interface Space {
  id: number
  workspace_id?: number
  name: string
  color: string
  position: number
  created_at: string
  agent_instructions: string
}

export interface Status {
  id: number
  list_id: number
  name: string
  color: string
  position: number
  is_done: boolean
}

export interface Folder {
  id: number
  space_id: number
  name: string
  position: number
  created_at: string
}

export interface List {
  id: number
  space_id: number
  folder_id: number | null
  name: string
  position: number
  created_at: string
  statuses: Status[]
}

export interface Member {
  id: number
  username: string
  name: string
  role: Role
  /** `false`: persona sin acceso (traída de otra herramienta). */
  can_login?: boolean
}

export interface WorkspaceMember {
  id: number
  username: string
  name: string
  role: WorkspaceRole
  can_login?: boolean
  all_spaces: boolean
  space_ids: number[]
}

export interface Invite {
  id: number
  workspace_id: number
  role: WorkspaceRole
  all_spaces: boolean
  space_ids: number[]
  space_names: string[]
  person_id: number | null
  person_name: string | null
  created_by_name: string | null
  expires_at: string
  created_at: string
}

export interface InviteInfo {
  workspace_name: string
  role: WorkspaceRole
  all_spaces: boolean
  space_names: string[]
  invited_by: string | null
  person_name: string | null
  expires_at: string
}

export interface UserRef {
  id: number
  username: string
  name: string
}

export type FieldKind = 'text' | 'number' | 'date' | 'select' | 'checkbox' | 'url' | 'person' | 'relation'

export interface FieldOption {
  id: string
  name: string
  color?: string | null
}

export interface CustomField {
  id: number
  space_id: number
  name: string
  kind: FieldKind
  options: FieldOption[]
  position: number
  /** Solo para esta lista o para las listas de esta carpeta; sin ellas, todo el espacio. */
  list_id?: number | null
  folder_id?: number | null
}

/** Campos que se usan en una lista (los del espacio, los de su carpeta y los suyos). */
export function fieldsForList(fields: CustomField[], list: { id: number; folder_id: number | null } | null | undefined): CustomField[] {
  if (!list) return fields.filter((f) => !f.list_id && !f.folder_id)
  return fields.filter((f) => (f.list_id ? f.list_id === list.id : f.folder_id ? f.folder_id === list.folder_id : true))
}

export interface SpaceTree extends Space {
  role: Role
  folders: Folder[]
  lists: List[]
  fields: CustomField[]
  members: Member[]
}

export type Freq = 'daily' | 'weekly' | 'monthly' | 'yearly'

export interface Recurrence {
  freq: Freq
  interval: number
  /** Al completarla: se reabre la misma (`reopen`, por defecto) o se crea una copia (`copy`). */
  mode?: 'reopen' | 'copy'
}

/** 0 = sin prioridad, 1 = urgente, 2 = alta, 3 = normal, 4 = baja */
export type Priority = 0 | 1 | 2 | 3 | 4

export interface Task {
  id: number
  list_id: number
  list_name: string
  space_id: number
  parent_id: number | null
  status_id: number
  status_name: string
  status_color: string
  is_done: boolean
  title: string
  description: string
  priority: Priority
  start_date: string | null
  due_date: string | null
  recurrence: Recurrence | null
  tags: string[]
  sprint_id: number | null
  points: number | null
  completed_at: string | null
  assignees: UserRef[]
  /** Valores de campos personalizados por id de campo. */
  fields: Record<string, unknown>
  position: number
  subtask_count: number
  /** Tiene dependencias sin terminar. */
  blocked: boolean
  /** Segundos registrados (incluye el temporizador en marcha). */
  time_spent: number
  created_at: string
  updated_at: string
  created_by_name: string | null
  updated_by_name: string | null
  /** Agente a través del cual se hizo; `null` = la interfaz. */
  created_via: string | null
  updated_via: string | null
}

export interface Comment {
  id: number
  task_id: number
  author: string
  user_id: number | null
  via: string | null
  body: string
  created_at: string
  /** Cuándo se editó por última vez (`null` si no se ha editado). */
  edited_at: string | null
}

export interface TaskRef {
  id: number
  title: string
  list_id: number
  status_name: string
  status_color: string
  is_done: boolean
}

export interface TimeEntry {
  id: number
  task_id: number
  task_title: string
  user_id: number
  user_name: string
  started_at: string
  ended_at: string | null
  duration: number
  note: string
  via: string | null
}

export interface Activity {
  id: number
  space_id: number
  task_id: number | null
  task_title: string
  user_name: string | null
  via: string | null
  kind: string
  data: Record<string, unknown>
  created_at: string
}

export interface Notification extends Activity {
  /** Id de la notificación (para marcarla como leída); `id` es el de la actividad. */
  notification_id: number
  read: boolean
}

export type ViewKind = 'list' | 'board' | 'table' | 'calendar' | 'gantt'

export interface SavedView {
  id: number
  list_id: number
  name: string
  kind: ViewKind
  config: Partial<ViewConfig>
  position: number
}

export interface TaskDetail extends Task {
  subtasks: Task[]
  comments: Comment[]
  statuses: Status[]
  blocked_by: TaskRef[]
  blocking: TaskRef[]
  time_entries: TimeEntry[]
  activity: Activity[]
  mentioned_in: DocRef[]
  reminders: Reminder[]
}

// ---------- Configuración de vistas ----------

export type FilterField = 'status' | 'priority' | 'assignee' | 'due' | 'tag' | `cf:${number}`

export interface Filter {
  field: FilterField
  op: string
  value?: unknown
}

export type GroupBy = 'status' | 'priority' | 'assignee' | 'due' | 'none' | `cf:${number}`
export type SortField = 'manual' | 'title' | 'priority' | 'due_date' | 'start_date' | 'created_at' | 'updated_at' | `cf:${number}`

export interface ViewConfig {
  filters: Filter[]
  match: 'all' | 'any'
  sort: { field: SortField; dir: 'asc' | 'desc' }
  group: GroupBy
  showClosed: boolean
  /** Columnas visibles de la tabla. */
  columns: string[]
}

export interface TaskFilter {
  list_id?: number
  folder_id?: number
  space_id?: number
  assignee_id?: number
  sprint_id?: number
  due_from?: string
  due_to?: string
  status_id?: number
  parent_id?: number
  top_level?: boolean
  q?: string
  include_done?: boolean
  limit?: number
}

export interface NewTask {
  list_id?: number
  parent_id?: number
  title: string
  description?: string
  status_id?: number
  priority?: Priority
  start_date?: string
  due_date?: string
  recurrence?: Recurrence | null
  tags?: string[]
  assignees?: number[]
  fields?: Record<string, unknown>
  sprint_id?: number
  points?: number
}

export interface TaskPatch {
  title?: string
  description?: string
  status_id?: number
  priority?: Priority
  /** `null` borra la fecha. */
  start_date?: string | null
  due_date?: string | null
  recurrence?: Recurrence | null
  tags?: string[]
  /** Reemplaza los responsables. */
  assignees?: number[]
  /** Cambia solo los campos indicados; `null` borra el valor. */
  fields?: Record<string, unknown>
  sprint_id?: number | null
  points?: number | null
  position?: number
  list_id?: number
  /** `null` convierte la subtarea en tarea principal. */
  parent_id?: number | null
}

// ---------- Fase 3 ----------

export interface DocRef {
  id: number
  title: string
}

export interface DocSummary {
  id: number
  space_id: number
  /** Doc del que es subpágina. */
  parent_id?: number | null
  /** Lista en la que está (solo los de primer nivel). */
  list_id?: number | null
  title: string
  position: number
  updated_at: string
  updated_by_name: string | null
  updated_via: string | null
}

export interface Doc extends DocSummary {
  /** Estado Yjs (base64) y su época, para editarlo sin conexión (solo en `GET /docs/{id}`). */
  ystate?: string
  yepoch?: string
  content: Record<string, unknown>
  markdown: string
  created_at: string
  created_by_name: string | null
  created_via: string | null
  mentions: TaskRef[]
}

export interface Sprint {
  id: number
  space_id: number
  name: string
  start_date: string
  end_date: string
  goal: string
}

export interface SprintReport extends Sprint {
  unit: 'points' | 'tasks'
  total: number
  done: number
  total_tasks: number
  done_tasks: number
  burndown: { date: string; remaining: number | null; ideal: number }[]
}

export interface Automation {
  id: number
  space_id: number
  list_id: number | null
  name: string
  enabled: boolean
  trigger: {
    event: string
    to?: unknown
    from?: string
    /** Por fecha y hora: hora (HH:MM). */
    at?: string
    /** due_date_arrives: días antes de la fecha límite (negativo = después). */
    days_before?: number
    /** schedule: cada día, semana (con `weekdays` 1-7), mes (con `day_of_month`) o una vez (`date`). */
    every?: 'day' | 'week' | 'month' | 'once'
    weekdays?: number[]
    day_of_month?: number
    date?: string
  }
  conditions: { field: string; op: string; value?: unknown }[]
  actions: ({ type: string } & Record<string, unknown>)[]
  run_count: number
  last_run_at: string | null
  last_error: string | null
}

export interface Reminder {
  id: number
  task_id: number
  task_title: string
  user_id: number
  remind_at: string
  note: string
  sent_at: string | null
  /** Relativo a la fecha límite: días antes (0 = ese día) y hora (HH:MM). */
  before_days?: number | null
  at_time?: string | null
}

export interface Template {
  id: number
  space_id: number
  kind: 'task' | 'list'
  name: string
  data: Record<string, unknown>
  created_at: string
}

export interface Widget {
  type: 'totals' | 'by_status' | 'by_priority' | 'by_assignee' | 'by_list' | 'completed_per_week' | 'time_by_task' | 'overdue' | 'sprint'
  title?: string
  sprint_id?: number
  /** Tamaño en el panel: una columna, dos o todo el ancho (por defecto, según el tipo). */
  size?: 'sm' | 'md' | 'lg'
  /** Filtros propios (si no, los del panel): lista, responsable («me» o usuario), etiqueta y prioridad. */
  list_id?: number | null
  assignee?: string
  tag?: string
  priority?: number
  /** Rango: semanas de «completadas por semana» y días del tiempo registrado. */
  weeks?: number
  days?: number
}

/** Filtros de `GET /spaces/{id}/stats`. */
export interface StatsQuery {
  list_id?: number
  assignee?: string
  tag?: string
  priority?: number
  weeks?: number
  days?: number
}

export interface Dashboard {
  id: number
  space_id: number
  name: string
  widgets: Widget[]
  position: number
}

export interface CountBy {
  key: string
  label: string
  color: string | null
  count: number
}

export interface SpaceStats {
  totals: {
    open: number
    done: number
    overdue: number
    due_this_week: number
    points_open: number
    points_done: number
    time_seconds: number
  }
  by_status: CountBy[]
  by_priority: CountBy[]
  by_assignee: CountBy[]
  by_list: CountBy[]
  completed_per_week: CountBy[]
  time_by_task: CountBy[]
  overdue: TaskRef[]
}

export interface UserSettings {
  ntfy_url?: string
  telegram_token?: string
  telegram_token_set?: boolean
  telegram_chat_id?: string
  browser_notifications?: boolean
  /** Ya vio la introducción. */
  onboarding_done?: boolean
}

// ---------- Exportar e importar ----------

export interface ImportReport {
  spaces: { id: number; name: string }[]
  counts: Record<string, number>
  warnings: string[]
  /** Personas sin acceso que se conservan. */
  people: string[]
  dry_run: boolean
}

export type CsvRole =
  | 'title' | 'description' | 'status' | 'done' | 'priority' | 'due' | 'start' | 'tags' | 'assignees'
  | 'list' | 'folder' | 'points' | 'sprint' | 'id' | 'parent' | 'created' | 'completed' | 'time_spent' | 'comments'
  | 'field' | 'ignored'

export interface CsvReport {
  columns: { name: string; role: CsvRole; field?: string }[]
  rows: number
  created: number
  lists_created: string[]
  statuses_created: string[]
  warnings: string[]
  errors: string[]
  sample: { title: string; list: string | null; status: string | null; done: boolean; priority: number | null; due_date: string | null; tags: string[]; parent: string | null }[]
  /** Personas sin acceso creadas (o que se crearían) para responsables, tiempo y comentarios. */
  people_created: string[]
  time_entries: number
  comments: number
  dry_run: boolean
}

export interface ClickUpPreview {
  user: { username: string; email: string }
  teams: { id: string; name: string; spaces: { id: string; name: string; lists: number; tasks: number }[] }[]
  calls: number
}

export interface ImportJob {
  status: 'running' | 'done' | 'error'
  step: string
  calls: number
  seconds: number
  report: ImportReport | null
  error: string | null
}

export interface PushDevice {
  id: number
  endpoint: string
  user_agent: string
  created_at: string
  last_ok_at: string | null
}

/**
 * Edición colaborativa de un doc. `live`: en vivo; `connecting`: aún no ha llegado; `offline`: sin
 * conexión, se edita la copia del dispositivo y se envía al volver; `readonly`: sin conexión y
 * sin copia (el doc no se había abierto antes), se muestra lo guardado.
 */
export interface CollabStatus {
  state: 'connecting' | 'live' | 'offline' | 'readonly'
  /** Nombres de las demás personas con el doc abierto. */
  others: string[]
}
