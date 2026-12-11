<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import {
  AlignLeft,
  Calendar,
  Check,
  ChevronLeft,
  Circle,
  Flag,
  List as ListIcon,
  ListTree,
  Tag,
  Trash2,
  X,
} from '@lucide/vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import StatusDot from '@/components/ui/StatusDot.vue'
import StatusPill from '@/components/ui/StatusPill.vue'
import { confirmDelete, dialogState } from '@/composables/dialog'
import { useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import { api } from '@/lib/api'
import { colorFor, fmtDateTime, parseTags, PRIORITIES } from '@/lib/format'
import type { Priority, Task, TaskDetail, TaskPatch } from '@/lib/types'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ taskId: number }>()
const emit = defineEmits<{ close: [] }>()

const ws = useWorkspace()
const { openTask } = useTaskNav()

const task = ref<TaskDetail | null>(null)
const comment = ref('')
const newSubtask = ref('')
const feed = ref<HTMLElement | null>(null)
const subInput = ref<HTMLInputElement | null>(null)

const location = computed(() => (task.value ? ws.findList(task.value.list_id) : null))
const status = computed(() => task.value?.statuses.find((s) => s.id === task.value!.status_id))

async function load() {
  try {
    task.value = await api.task(props.taskId)
  } catch {
    emit('close') // la tarea ya no existe
    return
  }
  await nextTick()
  if (feed.value) feed.value.scrollTop = feed.value.scrollHeight
}

watch(() => props.taskId, load, { immediate: true })
// Cambios hechos por un agente u otra ventana
watch(() => ws.remoteTick, load)

async function save(patch: TaskPatch, reload = false) {
  if (!task.value) return
  const updated = await guard(() => ws.updateTask(task.value!.id, patch))
  if (!updated) return
  if (reload) await load()
  else Object.assign(task.value, updated)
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

onMounted(() => document.addEventListener('keydown', onKey))
onBeforeUnmount(() => document.removeEventListener('keydown', onKey))
</script>

<template>
  <div class="modal-backdrop" @mousedown.self="emit('close')">
    <div v-if="task" class="modal" role="dialog" aria-modal="true" :aria-label="task.title">
      <div class="modal-top">
        <template v-if="location">
          <span class="crumb">
            <AvatarBadge :name="location.space.name" :color="location.space.color" />{{ location.space.name }}
          </span>
          <span class="sep">/</span>
          <span class="crumb"><ListIcon :size="14" />{{ location.list.name }}</span>
        </template>
        <template v-if="task.parent_id">
          <span class="sep">/</span>
          <button class="link" @click="openTask(task.parent_id)"><ChevronLeft :size="13" /> Tarea padre</button>
        </template>
        <div class="spacer" />
        <span class="small">#{{ task.id }}</span>
        <button class="icon-btn danger" title="Eliminar tarea" @click="remove"><Trash2 :size="15" /></button>
        <button class="icon-btn" title="Cerrar (Esc)" @click="emit('close')"><X :size="16" /></button>
      </div>

      <div class="modal-body">
        <div class="modal-main">
          <div class="status-row">
            <select
              class="status-select"
              :style="{ '--c': status?.color }"
              aria-label="Estado"
              :value="task.status_id"
              @change="save({ status_id: Number(($event.target as HTMLSelectElement).value) }, true)"
            >
              <option v-for="s in task.statuses" :key="s.id" :value="s.id">{{ s.name }}</option>
            </select>
            <button class="ghost" @click="toggle(task)">
              <Check :size="14" />{{ task.is_done ? 'Reabrir' : 'Completar' }}
            </button>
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
              <span><StatusPill :name="task.status_name" :color="task.status_color" /></span>
            </div>
            <div class="field">
              <span class="flabel"><Calendar :size="15" />Fecha límite</span>
              <input
                type="date"
                :value="task.due_date ?? ''"
                @change="save({ due_date: ($event.target as HTMLInputElement).value || null })"
              />
            </div>
            <div class="field">
              <span class="flabel"><Flag :size="15" />Prioridad</span>
              <select
                :value="task.priority"
                @change="save({ priority: Number(($event.target as HTMLSelectElement).value) as Priority })"
              >
                <option v-for="p in PRIORITIES" :key="p.value" :value="p.value">{{ p.label }}</option>
              </select>
            </div>
            <div class="field">
              <span class="flabel"><ListIcon :size="15" />Lista</span>
              <select
                :value="task.list_id"
                @change="save({ list_id: Number(($event.target as HTMLSelectElement).value) }, true)"
              >
                <optgroup v-for="s in ws.tree" :key="s.id" :label="s.name">
                  <option v-for="l in s.lists" :key="l.id" :value="l.id">{{ l.name }}</option>
                </optgroup>
              </select>
            </div>
            <div class="field">
              <span class="flabel"><Tag :size="15" />Etiquetas</span>
              <input
                :value="task.tags.join(', ')"
                placeholder="Vacío (separa con comas)"
                @change="save({ tags: parseTags(($event.target as HTMLInputElement).value) })"
              />
            </div>
          </div>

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
        </div>

        <aside class="activity">
          <div class="activity-head">Actividad</div>
          <div ref="feed" class="feed">
            <div class="event">
              <span>
                Creada<template v-if="task.created_by_name"> por <strong>{{ task.created_by_name }}</strong></template>
                <span v-if="task.created_via" class="via">vía {{ task.created_via }}</span>
                · {{ fmtDateTime(task.created_at) }}
              </span>
            </div>
            <div v-for="c in task.comments" :key="c.id" class="comment">
              <AvatarBadge :name="c.author" :color="colorFor(c.author)" round />
              <div>
                <div class="comment-head">
                  <strong>{{ c.author }}</strong>
                  <span v-if="c.via" class="via">vía {{ c.via }}</span>
                  <span class="muted small">{{ fmtDateTime(c.created_at) }}</span>
                </div>
                <div class="comment-body">{{ c.body }}</div>
              </div>
            </div>
            <div class="event">
              <span>
                Actualizada<template v-if="task.updated_by_name"> por <strong>{{ task.updated_by_name }}</strong></template>
                <span v-if="task.updated_via" class="via">vía {{ task.updated_via }}</span>
                · {{ fmtDateTime(task.updated_at) }}
              </span>
            </div>
          </div>
          <div class="composer">
            <textarea
              v-model="comment"
              placeholder="Escribe un comentario… (Ctrl+Enter)"
              @keydown.enter.ctrl.prevent="sendComment"
              @keydown.enter.meta.prevent="sendComment"
            />
            <button class="primary" @click="sendComment">Comentar</button>
          </div>
        </aside>
      </div>
    </div>
  </div>
</template>
