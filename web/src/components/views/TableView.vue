<script setup lang="ts">
// Tabla editable: cada celda guarda al cambiar.
import { computed, nextTick, ref } from 'vue'
import { Ban, ChevronDown, Flag, Maximize2, Plus } from '@lucide/vue'
import AssigneePicker from '@/components/ui/AssigneePicker.vue'
import DateTimePicker from '@/components/ui/DateTimePicker.vue'
import FieldInput from '@/components/ui/FieldInput.vue'
import QuickAdd from '@/components/ui/QuickAdd.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import StatusDot from '@/components/ui/StatusDot.vue'
import StatusPill from '@/components/ui/StatusPill.vue'
import TagsPicker from '@/components/ui/TagsPicker.vue'
import TimeLogButton from '@/components/ui/TimeLogButton.vue'
import { useTaskNav } from '@/composables/navigation'
import { ask } from '@/composables/dialog'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import { dueState, parseDurationMinutes, PRIORITIES, priorityInfo } from '@/lib/format'
import type { List, Priority, Task, TaskPatch } from '@/lib/types'
import { columnLabel, groupDefaults, groupTasks, type Group } from '@/lib/viewEngine'
import { useView } from '@/stores/view'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ list: List }>()
const ws = useWorkspace()
const view = useView()
const { openTask } = useTaskNav()

const collapsed = ref(new Set<string>())
const adders = ref<Record<string, InstanceType<typeof QuickAdd> | null>>({})

const statusOptions = computed(() => props.list.statuses.map((s) => ({ value: s.id, label: s.name, color: s.color })))
const priorityOptions = computed(() =>
  PRIORITIES.map((p) => ({
    value: p.value,
    label: p.label,
    ...(p.value ? { icon: Flag, color: priorityInfo(p.value).color } : {}),
  })),
)
/** Sugerencias de etiquetas: las que ya se usan en las tareas de esta lista. */
const allTags = computed(() => [...new Set(ws.tasks.flatMap((t) => t.tags))].sort((a, b) => a.localeCompare(b, 'es')))

const groups = computed(() => groupTasks(view.tasks, view.config.group, view.ctx, view.config.showClosed))
const columns = computed(() =>
  view.config.columns.filter((c) => !c.startsWith('cf:') || view.ctx.fields.some((f) => `cf:${f.id}` === c)),
)
const fieldFor = (col: string) => view.ctx.fields.find((f) => `cf:${f.id}` === col)
// Anchos fijos: cada fila es su propia cuadrícula, así que con `fr` no quedarían alineadas.
const WIDTHS: Record<string, number> = { status: 150, assignees: 140, start_date: 150, due_date: 150, priority: 140, tags: 200, time: 110 }
const widthOf = (col: string) => WIDTHS[col] ?? (fieldFor(col)?.kind === 'text' || fieldFor(col)?.kind === 'url' ? 200 : 160)
const grid = computed(() => ({
  gridTemplateColumns: `300px ${columns.value.map((c) => `${widthOf(c)}px`).join(' ')}`,
}))

function save(task: Task, patch: TaskPatch) {
  void guard(() => ws.updateTask(task.id, patch))
}

async function logTime(task: Task) {
  const raw = await ask('¿Cuánto tiempo registrar? (p. ej. 45, 1:30 o 1h 24m)')
  if (!raw) return
  const minutes = parseDurationMinutes(raw)
  if (minutes === null) {
    toast('No se reconoce el tiempo. Prueba con 45 min, 1:30 o 1h 24m.', 'error')
    return
  }
  const ok = await guard(() => api.addTime(task.id, { minutes }))
  if (ok) await ws.loadTasks()
}

function saveTitle(task: Task, e: Event) {
  const el = e.target as HTMLInputElement
  const title = el.value.trim()
  if (!title) el.value = task.title
  else if (title !== task.title) save(task, { title })
}

function toggleGroup(key: string) {
  const next = new Set(collapsed.value)
  if (!next.delete(key)) next.add(key)
  collapsed.value = next
}

async function openAdder(g: Group) {
  if (collapsed.value.has(g.key)) toggleGroup(g.key)
  await nextTick()
  adders.value[g.key]?.open()
}

function create(g: Group, title: string) {
  void guard(() => ws.createTask({ list_id: props.list.id, title, ...groupDefaults(g.key, view.config.group) }))
}
</script>

<template>
  <div class="tableview">
    <div class="table-scroll">
      <div class="trow thead" :style="grid">
        <div class="tcell">Nombre</div>
        <div v-for="c in columns" :key="c" class="tcell">{{ columnLabel(c, view.ctx.fields) }}</div>
      </div>

      <div v-for="g in groups" :key="g.key" class="tgroup" :class="{ collapsed: collapsed.has(g.key) }">
        <div v-if="view.config.group !== 'none'" class="group-head">
          <button class="caret" aria-label="Plegar" @click="toggleGroup(g.key)"><ChevronDown :size="14" /></button>
          <StatusPill :name="g.label" :color="g.color ?? 'var(--faint)'" />
          <span class="count">{{ g.tasks.length }}</span>
          <button class="icon-btn" title="Añadir tarea" @click="openAdder(g)"><Plus :size="14" /></button>
        </div>
        <div class="tgroup-body">
          <div v-for="task in g.tasks" :key="task.id" class="trow" :class="{ done: task.is_done }" :style="grid" :data-task-id="task.id" :data-task-title="task.title" :data-task-list="task.list_id">
            <div class="tcell cell-name">
              <StatusDot
                :color="task.status_color"
                :done="task.is_done"
                @toggle="guard(() => ws.toggleDone(task, list.statuses))"
              />
              <input class="cell-title" :value="task.title" :aria-label="`Título de ${task.title}`" @change="saveTitle(task, $event)" @keydown.enter="($event.target as HTMLInputElement).blur()" />
              <span v-if="task.blocked" class="blocked-badge" title="Bloqueada"><Ban :size="12" /></span>
              <button class="icon-btn open-btn" title="Abrir tarea" @click="openTask(task.id)"><Maximize2 :size="13" /></button>
            </div>
            <div v-for="c in columns" :key="c" class="tcell">
              <SelectMenu
                v-if="c === 'status'"
                :model-value="task.status_id"
                :options="statusOptions"
                label="Estado"
                variant="status"
                @update:model-value="save(task, { status_id: Number($event) })"
              />
              <AssigneePicker
                v-else-if="c === 'assignees'"
                :users="task.assignees"
                :members="view.ctx.members"
                compact
                @change="save(task, { assignees: $event })"
              />
              <DateTimePicker
                v-else-if="c === 'due_date'"
                :model-value="task.due_date"
                :class="dueState(task)"
                label="Fecha límite"
                variant="cell"
                placeholder="—"
                @update:model-value="save(task, { due_date: $event || null })"
              />
              <DateTimePicker
                v-else-if="c === 'start_date'"
                :model-value="task.start_date"
                label="Inicio"
                variant="cell"
                placeholder="—"
                @update:model-value="save(task, { start_date: $event || null })"
              />
              <SelectMenu
                v-else-if="c === 'priority'"
                :model-value="task.priority"
                :options="priorityOptions"
                label="Prioridad"
                variant="cell"
                @update:model-value="save(task, { priority: Number($event) as Priority })"
              />
              <TagsPicker
                v-else-if="c === 'tags'"
                :model-value="task.tags"
                :suggestions="allTags"
                label="Etiquetas"
                variant="cell"
                placeholder="—"
                @update:model-value="save(task, { tags: $event })"
              />
              <TimeLogButton v-else-if="c === 'time'" :seconds="task.time_spent" compact @log="logTime(task)" />
              <FieldInput
                v-else-if="fieldFor(c)"
                :field="fieldFor(c)!"
                :value="task.fields[String(fieldFor(c)!.id)]"
                :members="view.ctx.members"
                variant="cell"
                @change="save(task, { fields: { [String(fieldFor(c)!.id)]: $event } })"
              />
            </div>
          </div>
          <QuickAdd
            :ref="(el) => (adders[g.key] = el as InstanceType<typeof QuickAdd> | null)"
            @submit="create(g, $event)"
          />
        </div>
      </div>
      <p v-if="!view.tasks.length" class="muted small pad">No hay tareas que coincidan con la vista.</p>
    </div>
  </div>
</template>
