<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  AlignLeft,
  Ban,
  Bell,
  Calendar,
  CalendarClock,
  Check,
  ChevronLeft,
  Circle,
  FileText,
  Flag,
  Gauge,
  Hash,
  Link2,
  List as ListIcon,
  LayoutTemplate,
  ListTree,
  Pencil,
  Play,
  Plus,
  Repeat,
  Rocket,
  Square,
  Tag,
  Timer,
  Trash2,
  UserRound,
  X,
} from '@lucide/vue'
import AssigneePicker from '@/components/ui/AssigneePicker.vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import DateTimePicker from '@/components/ui/DateTimePicker.vue'
import FieldInput from '@/components/ui/FieldInput.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import StatusDot from '@/components/ui/StatusDot.vue'
import StatusPill from '@/components/ui/StatusPill.vue'
import TagsPicker from '@/components/ui/TagsPicker.vue'
import TimeInput from '@/components/ui/TimeInput.vue'
import TimeLogButton from '@/components/ui/TimeLogButton.vue'
import FieldCreator from './FieldCreator.vue'
import type { SelectOption } from '@/components/ui/select'
import { ask, confirmDelete, dialogState } from '@/composables/dialog'
import { useTaskNav } from '@/composables/navigation'
import { guard, toast } from '@/composables/toast'
import { describeActivity } from '@/lib/activityText'
import { api } from '@/lib/api'
import { colorFor, fmtClock, fmtDateTime, fmtDuration, parseDurationMinutes, PRIORITIES } from '@/lib/format'
import { fieldsForList } from '@/lib/types'
import type { Comment, Freq, List, Priority, SpaceTree, Sprint, Task, TaskDetail, TaskPatch } from '@/lib/types'
import { reminderPresets, toIsoWithZone } from '@/lib/reminders'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ taskId: number }>()
const emit = defineEmits<{ close: [] }>()

const ws = useWorkspace()
const session = useSession()
const { openTask } = useTaskNav()

const task = ref<TaskDetail | null>(null)
const comment = ref('')
const editingCommentId = ref<number | null>(null)
const editCommentBody = ref('')
const sideTab = ref<'comments' | 'activity'>('comments')
const newSubtask = ref('')
const feed = ref<HTMLElement | null>(null)
const subInput = ref<HTMLInputElement | null>(null)

const location = computed(() => (task.value ? ws.findList(task.value.list_id) : null))
const space = computed(() => (task.value ? ws.findSpace(task.value.space_id) : null))
const taskList = computed(() => space.value?.lists.find((l) => l.id === task.value?.list_id) ?? null)
/** Campos de la lista de la tarea (los del espacio, los de su carpeta y los suyos). */
const taskFields = computed(() => (space.value ? fieldsForList(space.value.fields, taskList.value) : []))
const timing = computed(() => ws.timer?.task_id === task.value?.id)

// Cronómetro en vivo
const now = ref(Date.now())
let clock: ReturnType<typeof setInterval> | undefined
const elapsed = computed(() => (ws.timer && timing.value ? (now.value - Date.parse(ws.timer.started_at)) / 1000 : 0))

/** Hora corta para el chat; la fecha completa va en el título y en el separador del día. */
function fmtTime(iso: string): string {
  const d = new Date(iso)
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
}

function dayLabel(iso: string): string {
  const d = new Date(iso)
  const today = new Date()
  const start = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime()
  const diff = Math.round((start(today) - start(d)) / 86_400_000)
  if (diff === 0) return 'Hoy'
  if (diff === 1) return 'Ayer'
  const sameYear = d.getFullYear() === today.getFullYear()
  return d.toLocaleDateString('es-ES', { day: 'numeric', month: 'long', ...(sameYear ? {} : { year: 'numeric' }) })
}

type ChatItem =
  | { type: 'day'; key: string; label: string }
  | { type: 'comment'; key: string; comment: Comment; mine: boolean }

/** Comentarios del más antiguo al más reciente, separados por día: vista de chat ordenada. */
const chatItems = computed<ChatItem[]>(() => {
  if (!task.value) return []
  const comments = [...task.value.comments].sort((a, b) => a.created_at.localeCompare(b.created_at) || a.id - b.id)
  const out: ChatItem[] = []
  let lastDay = ''
  for (const c of comments) {
    const d = new Date(c.created_at)
    const day = `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`
    if (day !== lastDay) {
      out.push({ type: 'day', key: `day-${day}`, label: dayLabel(c.created_at) })
      lastDay = day
    }
    out.push({ type: 'comment', key: `c${c.id}`, comment: c, mine: c.user_id === session.user?.id })
  }
  return out
})

/** Actividad del sistema, sin mezclarla con los comentarios. */
const activityEvents = computed(() => {
  if (!task.value) return []
  return task.value.activity
    .filter((a) => a.kind !== 'comment_added')
    .slice()
    .sort((a, b) => a.created_at.localeCompare(b.created_at) || a.id - b.id)
})

/** "Carpeta / Lista" o solo "Lista". */
function listLabel(s: SpaceTree, l: List): string {
  const folder = s.folders.find((f) => f.id === l.folder_id)
  return folder ? `${folder.name} / ${l.name}` : l.name
}

async function load() {
  try {
    task.value = await api.task(props.taskId)
  } catch {
    emit('close') // la tarea ya no existe
    return
  }
  await nextTick()
  if (feed.value) feed.value.scrollTop = sideTab.value === 'comments' ? feed.value.scrollHeight : 0
}

watch(
  () => props.taskId,
  () => {
    cancelEdit()
    sideTab.value = 'comments'
    void load()
  },
  { immediate: true },
)
watch(sideTab, async (tab) => {
  await nextTick()
  if (feed.value) feed.value.scrollTop = tab === 'comments' ? feed.value.scrollHeight : 0
})

// Sprints y etiquetas del espacio de la tarea
const sprints = ref<Sprint[]>([])
const spaceTags = ref<string[]>([])
watch(
  () => task.value?.space_id,
  async (sid) => {
    if (!sid) {
      sprints.value = []
      spaceTags.value = []
      return
    }
    sprints.value = (await guard(() => api.sprints(sid))) ?? []
    const rows = (await guard(() => api.tasks({ space_id: sid, include_done: true, limit: 500 }))) ?? []
    spaceTags.value = [...new Set(rows.flatMap((t) => t.tags))]
  },
  { immediate: true },
)

const statusOptions = computed<SelectOption[]>(() =>
  (task.value?.statuses ?? []).map((s) => ({ value: s.id, label: s.name, color: s.color })),
)
const priorityOptions = computed<SelectOption[]>(() =>
  PRIORITIES.map((p) => ({
    value: p.value,
    label: p.label,
    ...(p.value ? { icon: Flag, color: p.color } : {}),
  })),
)
const recurrenceOptions: SelectOption[] = [
  { value: '', label: 'No se repite' },
  { value: 'daily', label: 'Diaria' },
  { value: 'weekly', label: 'Semanal' },
  { value: 'monthly', label: 'Mensual' },
  { value: 'yearly', label: 'Anual' },
]
const recurrenceModeOptions: SelectOption[] = [
  { value: 'reopen', label: 'Al completarla: reabrir' },
  { value: 'copy', label: 'Al completarla: copiar' },
]
const listOptions = computed<SelectOption[]>(() =>
  ws.tree.flatMap((s) => s.lists.map((l) => ({ value: l.id, label: listLabel(s, l), group: s.name }))),
)
const sprintOptions = computed<SelectOption[]>(() => [
  { value: '', label: 'Sin sprint' },
  ...sprints.value.map((sp) => ({ value: sp.id, label: sp.name })),
])
const allTags = computed(() => {
  const set = new Set<string>(spaceTags.value)
  if (task.value) for (const t of task.value.tags) set.add(t)
  for (const t of ws.tasks) for (const tag of t.tags) set.add(tag)
  return [...set].sort((a, b) => a.localeCompare(b, 'es'))
})

function onPoints(e: Event) {
  const raw = (e.target as HTMLInputElement).value.trim().replace(',', '.')
  const points = raw === '' ? null : Number(raw)
  if (points !== null && (!Number.isFinite(points) || points < 0)) {
    ;(e.target as HTMLInputElement).value = task.value?.points?.toString() ?? ''
    return
  }
  if (points !== task.value?.points) void save({ points })
}

// ---------- Recordatorios ----------

const reminderAt = ref('')
const reminderNote = ref('')
const presets = computed(() => reminderPresets(new Date()))

async function addReminder(at?: Date) {
  if (!task.value) return
  const when = at ?? (reminderAt.value ? new Date(reminderAt.value) : null)
  if (!when || Number.isNaN(when.getTime())) return
  const r = await guard(() => api.addReminder(task.value!.id, { remind_at: toIsoWithZone(when), note: reminderNote.value.trim() }))
  if (!r) return
  reminderAt.value = ''
  reminderNote.value = ''
  void ws.settle()
  await load()
}

/** Relativo a la fecha límite: sigue a la fecha si cambia y se repite con la tarea. */
const relDays = ref(1)
const relTime = ref('09:00')
async function addRelativeReminder(days = relDays.value) {
  if (!task.value) return
  const r = await guard(() => api.addReminder(task.value!.id, { before_days: days, at_time: relTime.value || '09:00', note: reminderNote.value.trim() }))
  if (!r) return
  reminderNote.value = ''
  void ws.settle()
  await load()
}

/** «1 día antes de la fecha límite, a las 09:00». */
function relativeLabel(r: { before_days?: number | null; at_time?: string | null }) {
  const d = r.before_days ?? 0
  const when = d === 0 ? 'El día que vence' : d === 7 ? '1 semana antes' : `${d} ${d === 1 ? 'día' : 'días'} antes`
  return `${when}, a las ${r.at_time ?? '09:00'}`
}

async function deleteReminder(id: number) {
  await guard(() => api.deleteReminder(id))
  await load()
}

async function saveAsTemplate() {
  if (!task.value) return
  const name = await ask('Guardar como plantilla', task.value.title)
  if (!name) return
  const tpl = await guard(() => api.saveTaskTemplate(task.value!.id, name))
  if (tpl) toast(`Plantilla «${tpl.name}» guardada. Úsala desde Plantillas del espacio.`)
}
// Cambios hechos por un agente u otra ventana
watch(() => ws.remoteTick, load)

async function save(patch: TaskPatch) {
  if (!task.value) return
  const updated = await guard(() => ws.updateTask(task.value!.id, patch))
  if (updated) await load()
}

function onTitle(e: Event) {
  const el = e.target as HTMLTextAreaElement
  const title = el.value.trim()
  if (!title) el.value = task.value?.title ?? ''
  else if (title !== task.value?.title) void save({ title })
}

function onDescription(e: Event) {
  const description = (e.target as HTMLTextAreaElement).value
  if (description !== task.value?.description) void save({ description })
}

function onRecurrence(freq: string) {
  if (!freq) void save({ recurrence: null })
  else void save({ recurrence: { ...task.value?.recurrence, freq: freq as Freq, interval: task.value?.recurrence?.interval ?? 1 } })
}

function onRecurMode(mode: string) {
  if (task.value?.recurrence) void save({ recurrence: { ...task.value.recurrence, mode: mode === 'copy' ? 'copy' : 'reopen' } })
}

function onInterval(e: Event) {
  const n = Math.max(1, Math.min(365, Number((e.target as HTMLInputElement).value) || 1))
  if (task.value?.recurrence) void save({ recurrence: { ...task.value.recurrence, interval: n } })
}

async function toggle(t: Pick<Task, 'id' | 'is_done'>) {
  if (!task.value) return
  await guard(() => ws.toggleDone(t, task.value!.statuses))
  await load()
}

async function addSubtask() {
  const title = newSubtask.value.trim()
  if (!title || !task.value) return
  newSubtask.value = ''
  await guard(() => ws.createTask({ parent_id: task.value!.id, title }))
  await load()
  subInput.value?.focus()
}

async function sendComment() {
  const body = comment.value.trim()
  if (!body || !task.value) return
  comment.value = ''
  await guard(() => ws.addComment(task.value!.id, body))
  await load()
}

// Edición y borrado de comentarios propios
async function startEdit(c: Comment) {
  editingCommentId.value = c.id
  editCommentBody.value = c.body
  await nextTick()
  const el = document.querySelector<HTMLTextAreaElement>('.modal .comment-edit-input')
  el?.focus()
  el?.setSelectionRange(el.value.length, el.value.length)
}

function cancelEdit() {
  editingCommentId.value = null
  editCommentBody.value = ''
}

async function saveEdit(c: Comment) {
  if (!task.value) return
  const body = editCommentBody.value.trim()
  if (!body) return
  if (body === c.body) {
    cancelEdit()
    return
  }
  const updated = await guard(() => ws.editComment(task.value!.id, c.id, body))
  if (updated) {
    cancelEdit()
    await load()
  }
}

async function removeComment(c: Comment) {
  if (!task.value) return
  if (!(await confirmDelete('¿Eliminar comentario?', 'Se borrará este comentario de la tarea.'))) return
  await guard(() => ws.deleteComment(task.value!.id, c.id))
  if (editingCommentId.value === c.id) cancelEdit()
  await load()
}

// ---------- Tiempo ----------

async function toggleTimer() {
  if (!task.value) return
  if (timing.value) await guard(() => ws.stopTimer())
  else await guard(() => ws.startTimer(task.value!.id))
  await load()
}

async function logTime() {
  if (!task.value) return
  const raw = await ask('¿Cuánto tiempo registrar? (p. ej. 45, 1:30 o 1h 24m)')
  if (!raw) return
  const minutes = parseDurationMinutes(raw)
  if (minutes === null) {
    toast('No se reconoce el tiempo. Prueba con 45 min, 1:30 o 1h 24m.', 'error')
    return
  }
  await guard(() => api.addTime(task.value!.id, { minutes }))
  await ws.loadTasks()
  await load()
}

async function deleteEntry(id: number) {
  await guard(() => api.deleteTime(id))
  await ws.loadTasks()
  await load()
}

// ---------- Dependencias ----------

const depQuery = ref('')
const depResults = ref<Task[]>([])
let depTimer: ReturnType<typeof setTimeout> | undefined
watch(depQuery, (q) => {
  clearTimeout(depTimer)
  if (!q.trim() || !task.value) {
    depResults.value = []
    return
  }
  depTimer = setTimeout(async () => {
    const t = task.value!
    const exclude = new Set([t.id, ...t.blocked_by.map((x) => x.id)])
    depResults.value = ((await guard(() => api.tasks({ space_id: t.space_id, q: q.trim(), limit: 8 }))) ?? []).filter(
      (x) => !exclude.has(x.id),
    )
  }, 150)
})

async function addDependency(other: Task) {
  if (!task.value) return
  depQuery.value = ''
  depResults.value = []
  const detail = await guard(() => api.addDependency(task.value!.id, other.id))
  if (detail) {
    task.value = detail
    await ws.loadTasks()
  }
}

async function removeDependency(otherId: number) {
  if (!task.value) return
  const detail = await guard(() => api.removeDependency(task.value!.id, otherId))
  if (detail) {
    task.value = detail
    await ws.loadTasks()
  }
}

async function onFieldCreated() {
  await ws.loadTree()
  await load()
}

async function remove() {
  const t = task.value
  if (!t) return
  const extra = t.subtask_count ? ` y sus ${t.subtask_count} subtareas` : ''
  if (!(await confirmDelete('¿Eliminar tarea?', `Se borrará «${t.title}»${extra}.`))) return
  await guard(() => ws.deleteTask(t.id))
  if (t.parent_id) openTask(t.parent_id)
  else emit('close')
}

function onKey(e: KeyboardEvent) {
  if (e.key !== 'Escape' || dialogState.open) return
  const a = document.activeElement
  if (a instanceof HTMLElement && a.closest('.modal') && a.matches('input, textarea, select')) a.blur()
  else emit('close')
}

onMounted(() => {
  document.addEventListener('keydown', onKey)
  clock = setInterval(() => (now.value = Date.now()), 1000)
})
onBeforeUnmount(() => {
  document.removeEventListener('keydown', onKey)
  clearInterval(clock)
})
</script>

<template>
  <div class="modal-backdrop" @mousedown.self="emit('close')">
    <div v-if="task" class="modal" role="dialog" aria-modal="true" :aria-label="task.title">
      <div class="modal-top">
        <template v-if="location">
          <span class="crumb crumb-space">
            <AvatarBadge :name="location.space.name" :color="location.space.color" />{{ location.space.name }}
          </span>
          <template v-if="location.folder">
            <span class="sep">/</span><span class="crumb crumb-folder">{{ location.folder.name }}</span>
          </template>
          <span class="sep">/</span>
          <span class="crumb crumb-list"><ListIcon :size="14" />{{ location.list.name }}</span>
        </template>
        <template v-if="task.parent_id">
          <span class="sep">/</span>
          <button class="link" @click="openTask(task.parent_id)"><ChevronLeft :size="13" /> Tarea padre</button>
        </template>
        <div class="spacer" />
        <span class="small">#{{ task.id }}</span>
        <button class="icon-btn" title="Guardar como plantilla" @click="saveAsTemplate"><LayoutTemplate :size="15" /></button>
        <button class="icon-btn danger" title="Eliminar tarea" @click="remove"><Trash2 :size="15" /></button>
        <button class="icon-btn" title="Cerrar (Esc)" @click="emit('close')"><X :size="16" /></button>
      </div>

      <div class="modal-body">
        <div class="modal-main">
          <div class="status-row">
            <SelectMenu
              class="status-menu"
              :model-value="task.status_id"
              :options="statusOptions"
              label="Estado"
              variant="status"
              @update:model-value="save({ status_id: Number($event) })"
            />
            <button class="ghost" @click="toggle(task)">
              <Check :size="14" />{{ task.is_done ? 'Reabrir' : 'Completar' }}
            </button>
            <button class="ghost timer-btn" :class="{ running: timing }" @click="toggleTimer">
              <template v-if="timing"><Square :size="12" fill="currentColor" />{{ fmtClock(elapsed) }}</template>
              <template v-else><Play :size="13" />Iniciar temporizador</template>
            </button>
            <span v-if="task.blocked" class="blocked-note"><Ban :size="13" />Bloqueada</span>
          </div>

          <textarea
            :key="`title-${task.id}`"
            class="title-input"
            rows="1"
            aria-label="Título"
            :value="task.title"
            @change="onTitle"
            @keydown.enter.prevent="($event.target as HTMLTextAreaElement).blur()"
          />

          <div class="fields">
            <div class="field">
              <span class="flabel"><Circle :size="15" />Estado</span>
              <SelectMenu
                class="field-status"
                :model-value="task.status_id"
                :options="statusOptions"
                label="Estado"
                variant="status"
                @update:model-value="save({ status_id: Number($event) })"
              />
            </div>
            <div class="field">
              <span class="flabel"><UserRound :size="15" />Responsables</span>
              <AssigneePicker
                :users="task.assignees"
                :members="space?.members ?? []"
                @change="save({ assignees: $event })"
              />
            </div>
            <div class="field">
              <span class="flabel"><CalendarClock :size="15" />Inicio</span>
              <DateTimePicker
                :model-value="task.start_date"
                label="Inicio"
                placeholder="Sin fecha"
                :max="task.due_date ?? undefined"
                @update:model-value="save({ start_date: $event || null })"
              />
            </div>
            <div class="field">
              <span class="flabel"><Calendar :size="15" />Fecha límite</span>
              <DateTimePicker
                :model-value="task.due_date"
                label="Fecha límite"
                placeholder="Sin fecha"
                :min="task.start_date ?? undefined"
                @update:model-value="save({ due_date: $event || null })"
              />
            </div>
            <div class="field">
              <span class="flabel"><Flag :size="15" />Prioridad</span>
              <SelectMenu
                :model-value="task.priority"
                :options="priorityOptions"
                label="Prioridad"
                @update:model-value="save({ priority: Number($event) as Priority })"
              />
            </div>
            <div class="field">
              <span class="flabel"><Repeat :size="15" />Repetir</span>
              <span class="recurrence">
                <SelectMenu
                  class="recur-freq"
                  :model-value="task.recurrence?.freq ?? ''"
                  :options="recurrenceOptions"
                  label="Repetir"
                  @update:model-value="onRecurrence(String($event))"
                />
                <label v-if="task.recurrence" class="interval" title="Cada cuántos">
                  cada <input type="number" min="1" max="365" :value="task.recurrence.interval" @change="onInterval" />
                </label>
                <SelectMenu
                  v-if="task.recurrence"
                  class="recur-mode"
                  :model-value="task.recurrence.mode ?? 'reopen'"
                  :options="recurrenceModeOptions"
                  label="Al completarla"
                  title="Reabrir: la misma tarea vuelve a quedar pendiente con las fechas siguientes. Copiar: esta queda terminada en el historial y aparece una nueva (con sus subtareas)."
                  @update:model-value="onRecurMode(String($event))"
                />
              </span>
            </div>
            <div class="field">
              <span class="flabel"><ListIcon :size="15" />Lista</span>
              <SelectMenu
                :model-value="task.list_id"
                :options="listOptions"
                label="Lista"
                searchable
                @update:model-value="save({ list_id: Number($event) })"
              />
            </div>
            <div class="field">
              <span class="flabel"><Tag :size="15" />Etiquetas</span>
              <TagsPicker
                :model-value="task.tags"
                :suggestions="allTags"
                label="Etiquetas"
                placeholder="Vacío"
                @update:model-value="save({ tags: $event })"
              />
            </div>
            <div class="field">
              <span class="flabel"><Rocket :size="15" />Sprint</span>
              <SelectMenu
                :model-value="task.sprint_id ?? ''"
                :options="sprintOptions"
                label="Sprint"
                searchable
                @update:model-value="save({ sprint_id: Number($event) || null })"
              />
            </div>
            <div class="field">
              <span class="flabel"><Gauge :size="15" />Puntos</span>
              <input type="number" min="0" step="0.5" :value="task.points ?? ''" placeholder="—" @change="onPoints" />
            </div>
            <div class="field">
              <span class="flabel"><Timer :size="15" />Tiempo</span>
              <span class="time-slot"><TimeLogButton :seconds="task.time_spent" @log="logTime" /></span>
            </div>
            <div v-for="f in taskFields" :key="f.id" class="field">
              <span class="flabel"><Hash :size="15" />{{ f.name }}</span>
              <FieldInput
                :field="f"
                :value="task.fields[String(f.id)]"
                :members="space?.members ?? []"
                @change="save({ fields: { [String(f.id)]: $event } })"
              />
            </div>
          </div>
          <FieldCreator
            v-if="space"
            :space-id="space.id"
            :list="taskList"
            :folder="space.folders.find((f) => f.id === taskList?.folder_id) ?? null"
            @created="onFieldCreated"
          />

          <div class="section-title"><AlignLeft :size="16" />Descripción</div>
          <textarea
            :key="`desc-${task.id}`"
            class="desc"
            placeholder="Añade una descripción…"
            :value="task.description"
            @change="onDescription"
          />

          <div class="section-title">
            <ListTree :size="16" />Subtareas <span class="count">{{ task.subtasks.length }}</span>
          </div>
          <div class="subtasks">
            <div v-for="s in task.subtasks" :key="s.id" class="subtask" :class="{ done: s.is_done }">
              <StatusDot :color="s.status_color" :done="s.is_done" @toggle="toggle(s)" />
              <span class="name" @click="openTask(s.id)">{{ s.title }}</span>
              <StatusPill :name="s.status_name" :color="s.status_color" small />
            </div>
            <input
              ref="subInput"
              v-model="newSubtask"
              class="quick-input"
              placeholder="+ Añadir subtarea (Enter)"
              @keydown.enter="addSubtask"
            />
          </div>

          <div class="section-title"><Link2 :size="16" />Dependencias</div>
          <div class="deps">
            <div v-if="task.blocked_by.length" class="dep-group">
              <span class="dep-label">Esperando a</span>
              <div v-for="d in task.blocked_by" :key="d.id" class="subtask" :class="{ done: d.is_done }">
                <Ban v-if="!d.is_done" :size="14" class="dep-icon" />
                <Check v-else :size="14" class="dep-icon ok" />
                <span class="name" @click="openTask(d.id)">{{ d.title }}</span>
                <StatusPill :name="d.status_name" :color="d.status_color" small />
                <button class="icon-btn" title="Quitar" @click="removeDependency(d.id)"><X :size="13" /></button>
              </div>
            </div>
            <div v-if="task.blocking.length" class="dep-group">
              <span class="dep-label">Bloquea a</span>
              <div v-for="d in task.blocking" :key="d.id" class="subtask" :class="{ done: d.is_done }">
                <span class="name" @click="openTask(d.id)">{{ d.title }}</span>
                <StatusPill :name="d.status_name" :color="d.status_color" small />
              </div>
            </div>
            <div class="dep-add">
              <input v-model="depQuery" class="quick-input" placeholder="+ Esperar a otra tarea (busca por nombre)" />
              <div v-if="depResults.length" class="dep-results">
                <button v-for="r in depResults" :key="r.id" class="menu-item" @click="addDependency(r)">
                  <Plus :size="13" />{{ r.title }} <span class="muted small">{{ r.list_name }}</span>
                </button>
              </div>
            </div>
          </div>

          <div class="section-title"><Bell :size="16" />Recordatorios</div>
          <div class="reminders">
            <div v-for="r in task.reminders" :key="r.id" class="reminder">
              <Bell :size="13" class="muted" />
              <div class="reminder-main">
                <div class="reminder-when">
                  <strong v-if="r.before_days !== null && r.before_days !== undefined">{{ relativeLabel(r) }}</strong>
                  <strong v-else>{{ fmtDateTime(r.remind_at) }}</strong>
                  <span v-if="r.before_days !== null && r.before_days !== undefined" class="muted small">({{ fmtDateTime(r.remind_at) }})</span>
                </div>
                <span v-if="r.note" class="reminder-note">{{ r.note }}</span>
              </div>
              <button class="icon-btn danger" title="Quitar recordatorio" @click="deleteReminder(r.id)"><X :size="13" /></button>
            </div>

            <div class="reminder-add reminder-composer">
              <div class="reminder-composer-head"><Bell :size="13" />Recordatorio puntual</div>
              <div class="reminder-presets">
                <button v-for="p in presets" :key="p.label" class="chip" @click="addReminder(p.at)">{{ p.label }}</button>
              </div>
              <div class="reminder-controls">
                <DateTimePicker
                  v-model="reminderAt"
                  mode="datetime"
                  label="Fecha y hora del recordatorio"
                  placeholder="Fecha y hora"
                />
                <input v-model="reminderNote" placeholder="Nota (opcional)" aria-label="Nota" @keydown.enter="addReminder()" />
                <button class="ghost reminder-btn" :disabled="!reminderAt" @click="addReminder()"><Plus :size="13" />Añadir</button>
              </div>
            </div>

            <div v-if="task.due_date" class="reminder-add reminder-composer">
              <div class="reminder-composer-head"><CalendarClock :size="13" />Antes de la fecha límite</div>
              <div class="reminder-presets">
                <button class="chip" @click="addRelativeReminder(0)">El día que vence</button>
                <button class="chip" @click="addRelativeReminder(1)">1 día antes</button>
                <button class="chip" @click="addRelativeReminder(7)">1 semana antes</button>
              </div>
              <div class="reminder-controls">
                <label class="reminder-days">
                  <input v-model.number="relDays" type="number" min="0" max="365" aria-label="Días antes" />
                  <span class="muted">días antes, a las</span>
                </label>
                <TimeInput v-model="relTime" label="Hora" />
                <button class="ghost reminder-btn" @click="addRelativeReminder()"><Plus :size="13" />Añadir</button>
              </div>
            </div>

            <p class="muted small reminder-help">
              Llegan a tu bandeja y, si los configuras en Ajustes → Notificaciones, a ntfy, Telegram o el escritorio. Los
              relativos a la fecha límite la siguen si cambia y vuelven cuando la tarea se repite.
            </p>
          </div>

          <template v-if="task.mentioned_in.length">
            <div class="section-title"><FileText :size="16" />Mencionada en</div>
            <div class="task-links">
              <RouterLink
                v-for="d in task.mentioned_in"
                :key="d.id"
                :to="{ name: 'doc', params: { docId: d.id } }"
                class="task-link"
                style="text-decoration: none"
                @click="emit('close')"
              >
                <FileText :size="14" class="muted" />{{ d.title }}
              </RouterLink>
            </div>
          </template>

          <template v-if="task.time_entries.length">
            <div class="section-title"><Timer :size="16" />Registros de tiempo <span class="count">{{ task.time_entries.length }}</span></div>
            <div class="time-entries">
              <div v-for="e in task.time_entries" :key="e.id" class="time-entry" :class="{ running: !e.ended_at }">
                <span class="time-entry-duration">{{ e.ended_at ? fmtDuration(e.duration) : 'En marcha' }}</span>
                <div class="time-entry-main">
                  <div class="time-entry-meta">
                    <span>{{ e.user_name }}</span>
                    <span class="time-entry-sep">·</span>
                    <span>{{ fmtDateTime(e.started_at) }}</span>
                    <span v-if="e.via" class="via">vía {{ e.via }}</span>
                  </div>
                  <p v-if="e.note" class="time-entry-note">{{ e.note }}</p>
                </div>
                <button
                  v-if="e.user_id === session.user?.id && e.ended_at"
                  class="icon-btn danger time-entry-del"
                  title="Borrar registro"
                  @click="deleteEntry(e.id)"
                >
                  <Trash2 :size="13" />
                </button>
              </div>
            </div>
          </template>
        </div>

        <aside class="activity">
          <div class="activity-head">
            <div class="activity-tabs" role="tablist" aria-label="Comentarios y actividad">
              <button
                type="button"
                role="tab"
                :aria-selected="sideTab === 'comments'"
                :class="{ active: sideTab === 'comments' }"
                @click="sideTab = 'comments'"
              >
                Comentarios <span v-if="task.comments.length" class="activity-count">{{ task.comments.length }}</span>
              </button>
              <button
                type="button"
                role="tab"
                :aria-selected="sideTab === 'activity'"
                :class="{ active: sideTab === 'activity' }"
                @click="sideTab = 'activity'"
              >
                Actividad
              </button>
            </div>
          </div>
          <div ref="feed" class="feed" :class="sideTab === 'comments' ? 'feed-chat' : 'feed-events'">
            <template v-if="sideTab === 'comments'">
              <p v-if="!chatItems.length" class="chat-empty">Todavía no hay comentarios. Escribe el primero abajo.</p>
              <template v-for="item in chatItems" :key="item.key">
                <div v-if="item.type === 'day'" class="chat-day"><span>{{ item.label }}</span></div>
                <div
                  v-else
                  class="comment"
                  :class="{ mine: item.mine, editing: editingCommentId === item.comment.id }"
                >
                  <AvatarBadge :name="item.comment.author" :color="colorFor(item.comment.author)" round />
                  <div class="comment-main">
                    <div class="comment-head">
                      <strong>{{ item.comment.author }}</strong>
                      <span v-if="item.comment.via" class="via">vía {{ item.comment.via }}</span>
                      <span class="comment-time" :title="fmtDateTime(item.comment.created_at)">
                        {{ fmtTime(item.comment.created_at) }}
                        <template v-if="item.comment.edited_at">
                          · <span :title="`Editado ${fmtDateTime(item.comment.edited_at)}`">editado</span>
                        </template>
                      </span>
                      <span v-if="item.mine && editingCommentId !== item.comment.id" class="comment-actions">
                        <button
                          class="icon-btn"
                          title="Editar comentario"
                          aria-label="Editar comentario"
                          @click="startEdit(item.comment)"
                        >
                          <Pencil :size="12" />
                        </button>
                        <button
                          class="icon-btn danger"
                          title="Borrar comentario"
                          aria-label="Borrar comentario"
                          @click="removeComment(item.comment)"
                        >
                          <Trash2 :size="12" />
                        </button>
                      </span>
                    </div>
                    <div v-if="editingCommentId === item.comment.id" class="comment-edit">
                      <textarea
                        v-model="editCommentBody"
                        class="comment-edit-input"
                        rows="3"
                        aria-label="Editar comentario"
                        @keydown.esc.prevent="cancelEdit"
                        @keydown.enter.ctrl.prevent="saveEdit(item.comment)"
                        @keydown.enter.meta.prevent="saveEdit(item.comment)"
                      />
                      <div class="comment-edit-actions">
                        <button class="ghost" @click="cancelEdit">Cancelar</button>
                        <button class="primary" :disabled="!editCommentBody.trim()" @click="saveEdit(item.comment)">
                          Guardar
                        </button>
                      </div>
                    </div>
                    <div v-else class="comment-body">{{ item.comment.body }}</div>
                  </div>
                </div>
              </template>
            </template>
            <template v-else>
              <p v-if="!activityEvents.length" class="chat-empty">Todavía no hay actividad en esta tarea.</p>
              <div v-for="a in activityEvents" :key="`a${a.id}`" class="event">
                <span>
                  <strong>{{ a.user_name ?? 'Alguien' }}</strong>
                  <span v-if="a.via" class="via">vía {{ a.via }}</span>
                  {{ describeActivity(a) }} · {{ fmtDateTime(a.created_at) }}
                </span>
              </div>
            </template>
          </div>
          <div v-if="sideTab === 'comments'" class="composer">
            <textarea
              v-model="comment"
              placeholder="Escribe un mensaje… (Ctrl+Enter)"
              @keydown.enter.ctrl.prevent="sendComment"
              @keydown.enter.meta.prevent="sendComment"
            />
            <button class="primary" @click="sendComment">Enviar</button>
          </div>
        </aside>
      </div>
    </div>
  </div>
</template>
