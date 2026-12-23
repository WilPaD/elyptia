<script setup lang="ts">
// Automatizaciones del espacio: lista con interruptor y editor «cuando… si… entonces…».
import { computed, ref, watch } from 'vue'
import { Pencil, Plus, Trash2, X, Zap } from '@lucide/vue'
import AppSwitch from '@/components/ui/AppSwitch.vue'
import FormDialog from '@/components/ui/FormDialog.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import type { SelectOption } from '@/components/ui/select'
import { confirmDelete } from '@/composables/dialog'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import {
  ACTIONS,
  CONDITION_FIELDS,
  EVENTS,
  WEEKDAYS,
  blankTrigger,
  describeAutomation,
  needsValue,
  opsFor,
  validateRule,
  type Action,
  type Condition,
  type Trigger,
} from '@/lib/automations'
import { PRIORITIES, fmtDateTime } from '@/lib/format'
import type { Automation } from '@/lib/types'
import { useWorkspace } from '@/stores/workspace'
import DateTimePicker from '@/components/ui/DateTimePicker.vue'
import TimeInput from '@/components/ui/TimeInput.vue'

const props = defineProps<{ spaceId: number }>()
const ws = useWorkspace()
const space = computed(() => ws.findSpace(props.spaceId))

const items = ref<Automation[]>([])
async function load() {
  items.value = (await guard(() => api.automations(props.spaceId))) ?? []
}
watch([() => props.spaceId, () => ws.remoteTick], load, { immediate: true })

/** Nombres de estado de todas las listas del espacio (sin repetir). */
const statusNames = computed(() => [...new Set(space.value?.lists.flatMap((l) => l.statuses.map((s) => s.name)) ?? [])])

// Opciones de los selectores propios (SelectMenu)
const eventOptions: SelectOption[] = EVENTS.map((e) => ({ value: e.value, label: e.label }))
const actionTypeOptions: SelectOption[] = ACTIONS.map((a) => ({ value: a.value, label: a.label }))
const dueDirOptions: SelectOption[] = [
  { value: 'before', label: 'antes' },
  { value: 'after', label: 'después' },
]
const everyOptions: SelectOption[] = [
  { value: 'day', label: 'cada día' },
  { value: 'week', label: 'cada semana' },
  { value: 'month', label: 'cada mes' },
  { value: 'once', label: 'una vez' },
]
const scopeOptions = computed<SelectOption[]>(() => [
  { value: null, label: 'Todo el espacio' },
  ...(space.value?.lists ?? []).map((l) => ({ value: l.id, label: l.name })),
])
const statusOptions = computed<SelectOption[]>(() => statusNames.value.map((s) => ({ value: s, label: s })))
const priorityOptions: SelectOption[] = PRIORITIES.map((p) => ({ value: p.value, label: p.label, color: p.color }))
const anyStatusOptions = computed<SelectOption[]>(() => [
  { value: undefined, label: 'cualquiera' },
  ...statusOptions.value,
])
const anyPriorityOptions: SelectOption[] = [
  { value: undefined, label: 'cualquiera' },
  ...priorityOptions,
]
const conditionFieldOptions = computed<SelectOption[]>(() => [
  ...CONDITION_FIELDS.map((f) => ({ value: f.value, label: f.label })),
  ...(space.value?.fields ?? []).map((f) => ({ value: `cf:${f.name}`, label: f.name })),
])
const assigneeOptions = computed<SelectOption[]>(() => [
  { value: 'me', label: 'Mí' },
  ...(space.value?.members ?? []).map((m) => ({ value: m.username, label: m.name })),
])
const actionAssigneeOptions = computed<SelectOption[]>(() => [
  { value: 'me', label: 'Quien lo provoca' },
  ...(space.value?.members ?? []).map((m) => ({ value: m.username, label: m.name })),
])
const listOptions = computed<SelectOption[]>(() =>
  (space.value?.lists ?? []).map((l) => ({ value: l.id, label: l.name })),
)
const fieldOptions = computed<SelectOption[]>(() =>
  (space.value?.fields ?? []).map((f) => ({ value: f.name, label: f.name })),
)
function opOptions(field: string): SelectOption[] {
  return opsFor(field).map((o) => ({ value: o.value, label: o.label }))
}

// ---------- Editor ----------
interface Draft {
  id: number | null
  name: string
  list_id: number | null
  enabled: boolean
  trigger: Trigger
  conditions: Condition[]
  actions: Action[]
}
const draft = ref<Draft | null>(null)
const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v)) as T

function create() {
  draft.value = {
    id: null,
    name: '',
    list_id: null,
    enabled: true,
    trigger: { event: 'task_created' },
    conditions: [],
    actions: [ACTIONS[0]!.blank()],
  }
}

function edit(a: Automation) {
  draft.value = clone({ id: a.id, name: a.name, list_id: a.list_id, enabled: a.enabled, trigger: a.trigger, conditions: a.conditions, actions: a.actions })
}

const toFor = computed(() => EVENTS.find((e) => e.value === draft.value?.trigger.event)?.to)
function changeEvent(event: string) {
  if (draft.value) draft.value.trigger = blankTrigger(event)
}

/** «Se acerca la fecha límite»: N días antes o después. */
const dueDays = computed({
  get: () => Math.abs(Number(draft.value?.trigger.days_before ?? 0)),
  set: (n: number) => {
    if (!draft.value) return
    const after = Number(draft.value.trigger.days_before ?? 0) < 0
    draft.value.trigger.days_before = after ? -Math.abs(n) : Math.abs(n)
  },
})
const dueDir = computed({
  get: () => (Number(draft.value?.trigger.days_before ?? 0) < 0 ? 'after' : 'before'),
  set: (dir: string) => {
    if (draft.value) draft.value.trigger.days_before = dir === 'after' ? -dueDays.value : dueDays.value
  },
})
function toggleWeekday(d: number) {
  const t = draft.value?.trigger
  if (!t) return
  const days = new Set(t.weekdays ?? [])
  if (days.has(d)) days.delete(d)
  else days.add(d)
  t.weekdays = [...days].sort()
}
function changeEvery(every: string) {
  const t = draft.value?.trigger
  if (!t) return
  t.every = every as typeof t.every
  delete t.weekdays
  delete t.day_of_month
  delete t.date
  if (every === 'week') t.weekdays = [1]
  if (every === 'month') t.day_of_month = 1
}

function addCondition() {
  draft.value?.conditions.push({ field: 'priority', op: 'is', value: 1 })
}

function changeConditionField(c: Condition, field?: string) {
  if (field !== undefined) c.field = field
  c.op = opsFor(c.field)[0]!.value
  c.value = c.field === 'priority' ? 1 : ''
}

function changeActionType(i: number, type: string) {
  if (draft.value) draft.value.actions[i] = ACTIONS.find((x) => x.value === type)!.blank()
}

async function save() {
  const d = draft.value
  if (!d) return
  const error = validateRule(d)
  if (error) return toast(error, 'error')
  const body = { name: d.name.trim(), list_id: d.list_id, enabled: d.enabled, trigger: d.trigger, conditions: d.conditions, actions: d.actions }
  const saved = await guard(() => (d.id === null ? api.createAutomation(props.spaceId, body) : api.updateAutomation(d.id, body)))
  if (!saved) return
  draft.value = null
  await load()
}

async function toggle(a: Automation, enabled = !a.enabled) {
  const saved = await guard(() => api.updateAutomation(a.id, { enabled }))
  if (saved) a.enabled = saved.enabled
}

async function remove(a: Automation) {
  if (!(await confirmDelete(`¿Eliminar la automatización «${a.name}»?`, 'Las tareas no cambian.'))) return
  await guard(() => api.deleteAutomation(a.id))
  await load()
}

const preview = computed(() => (draft.value ? describeAutomation(draft.value, space.value) : ''))
</script>

<template>
  <div class="page">
    <div class="page-head">
      <p class="muted" style="margin: 0; max-width: 640px">
        Reglas que actúan solas cuando pasa algo en una tarea del espacio, cuando se acerca una fecha límite o a la hora
        que digas (p. ej. «cada lunes a las 8:00, crear la revisión semanal»). Los cambios aparecen en la actividad como
        «vía Automatización». Una automatización no dispara otras.
      </p>
      <div class="spacer" />
      <button class="primary" @click="create"><Plus :size="14" />Automatización</button>
    </div>

    <div class="cards">
      <section v-for="a in items" :key="a.id" class="wcard auto-card" :style="{ opacity: a.enabled ? 1 : 0.6 }">
        <div class="wcard-head">
          <Zap :size="15" class="auto-zap" :class="{ on: a.enabled }" />{{ a.name }}
          <span class="row-actions">
            <button class="icon-btn" title="Editar" @click="edit(a)"><Pencil :size="14" /></button>
            <button class="icon-btn danger" title="Eliminar" @click="remove(a)"><Trash2 :size="14" /></button>
          </span>
          <AppSwitch
            :model-value="a.enabled"
            :title="a.enabled ? 'Activa' : 'Pausada'"
            :aria-label="a.enabled ? `Pausar automatización ${a.name}` : `Activar automatización ${a.name}`"
            @update:model-value="toggle(a, $event)"
          />
        </div>
        <div class="auto-summary">{{ describeAutomation(a, space) }}</div>
        <div class="muted small" style="margin-top: 8px">
          <template v-if="a.list_id">Solo en {{ space?.lists.find((l) => l.id === a.list_id)?.name }} · </template>
          {{ a.run_count ? `${a.run_count} ${a.run_count === 1 ? 'vez' : 'veces'}, la última ${fmtDateTime(a.last_run_at!)}` : 'Aún no se ha ejecutado' }}
        </div>
        <div v-if="a.last_error" class="auto-error">Último error: {{ a.last_error }}</div>
      </section>
    </div>
    <div v-if="!items.length" class="empty">
      <h2>Sin automatizaciones</h2>
      <p>Por ejemplo: «cuando se complete una tarea urgente, comentar y asignármela» o «al crear una tarea, que venza en 3 días».</p>
      <button class="primary" @click="create"><Plus :size="14" />Crear automatización</button>
    </div>
  </div>

  <FormDialog v-if="draft" :title="draft.id === null ? 'Nueva automatización' : 'Editar automatización'" wide @close="draft = null" @submit="save">
    <div class="form-grid">
      <label for="au-name">Nombre</label>
      <input id="au-name" v-model="draft.name" placeholder="Ej.: Asignar urgentes" />
      <label>Ámbito</label>
      <SelectMenu
        :model-value="draft.list_id"
        :options="scopeOptions"
        label="Ámbito"
        @update:model-value="draft.list_id = $event === null || $event === undefined ? null : Number($event)"
      />
    </div>

    <div class="section-title">Cuando…</div>
    <div class="rule">
      <SelectMenu
        :model-value="draft.trigger.event"
        :options="eventOptions"
        label="Disparador"
        variant="inline"
        :menu-width="290"
        @update:model-value="changeEvent(String($event))"
      />
      <template v-if="draft.trigger.event === 'due_date_arrives'">
        <input v-model.number="dueDays" type="number" min="0" max="365" style="width: 70px" aria-label="Días" />
        <span class="muted">días</span>
        <SelectMenu
          :model-value="dueDir"
          :options="dueDirOptions"
          label="Antes o después"
          variant="inline"
          @update:model-value="dueDir = String($event)"
        />
        <span class="muted">(0 = ese día), a las</span>
        <TimeInput v-model="draft.trigger.at" label="Hora" />
      </template>
      <template v-if="draft.trigger.event === 'schedule'">
        <SelectMenu
          :model-value="draft.trigger.every"
          :options="everyOptions"
          label="Frecuencia"
          variant="inline"
          @update:model-value="changeEvery(String($event))"
        />
        <span v-if="draft.trigger.every === 'week'" class="weekday-picker" role="group" aria-label="Días de la semana">
          <button
            v-for="(w, i) in WEEKDAYS"
            :key="w"
            type="button"
            class="chip"
            :class="{ on: draft.trigger.weekdays?.includes(i + 1) }"
            :title="w"
            :aria-pressed="draft.trigger.weekdays?.includes(i + 1)"
            @click="toggleWeekday(i + 1)"
          >
            {{ w.slice(0, 2) }}
          </button>
        </span>
        <template v-if="draft.trigger.every === 'month'">
          <span class="muted">el día</span>
          <input v-model.number="draft.trigger.day_of_month" type="number" min="1" max="31" style="width: 64px" aria-label="Día del mes" />
        </template>
        <DateTimePicker
          v-if="draft.trigger.every === 'once'"
          v-model="draft.trigger.date"
          label="Fecha"
          placeholder="Fecha"
          :clearable="false"
        />
        <span class="muted">a las</span>
        <TimeInput v-model="draft.trigger.at" label="Hora" />
      </template>
      <template v-if="toFor === 'status'">
        <span class="muted">a</span>
        <SelectMenu
          :model-value="draft.trigger.to as string | number | null | undefined"
          :options="anyStatusOptions"
          label="Estado nuevo"
          variant="inline"
          @update:model-value="draft.trigger.to = $event"
        />
      </template>
      <template v-else-if="toFor === 'priority'">
        <span class="muted">a</span>
        <SelectMenu
          :model-value="draft.trigger.to as string | number | null | undefined"
          :options="anyPriorityOptions"
          label="Prioridad nueva"
          variant="inline"
          @update:model-value="draft.trigger.to = $event"
        />
      </template>
    </div>

    <div class="section-title">
      Si…
      <span class="muted small">{{
        draft.trigger.event === 'schedule'
          ? '(las tareas abiertas que cumplan todas; obligatorio si se cambian tareas)'
          : '(opcional; deben cumplirse todas)'
      }}</span>
    </div>
    <div v-for="(c, i) in draft.conditions" :key="i" class="rule">
      <SelectMenu
        :model-value="c.field"
        :options="conditionFieldOptions"
        label="Campo"
        variant="inline"
        @update:model-value="changeConditionField(c, String($event))"
      />
      <SelectMenu
        :model-value="c.op"
        :options="opOptions(c.field)"
        label="Operador"
        variant="inline"
        @update:model-value="c.op = String($event)"
      />
      <template v-if="needsValue(c.op)">
        <SelectMenu
          v-if="c.field === 'priority'"
          :model-value="typeof c.value === 'number' ? c.value : null"
          :options="priorityOptions"
          label="Valor"
          variant="inline"
          @update:model-value="c.value = $event"
        />
        <SelectMenu
          v-else-if="c.field === 'status'"
          :model-value="typeof c.value === 'string' ? c.value : null"
          :options="statusOptions"
          label="Valor"
          variant="inline"
          @update:model-value="c.value = $event"
        />
        <SelectMenu
          v-else-if="c.field === 'assignee'"
          :model-value="typeof c.value === 'string' ? c.value : null"
          :options="assigneeOptions"
          label="Valor"
          variant="inline"
          @update:model-value="c.value = $event"
        />
        <input v-else v-model="c.value" aria-label="Valor" placeholder="Valor" />
      </template>
      <button type="button" class="icon-btn danger" title="Quitar condición" @click="draft.conditions.splice(i, 1)"><X :size="14" /></button>
    </div>
    <button type="button" class="add-inline" @click="addCondition"><Plus :size="14" />Condición</button>

    <div class="section-title">Entonces…</div>
    <div v-for="(a, i) in draft.actions" :key="i" class="rule">
      <SelectMenu
        :model-value="a.type"
        :options="actionTypeOptions"
        label="Acción"
        variant="inline"
        :menu-width="280"
        @update:model-value="changeActionType(i, String($event))"
      />
      <SelectMenu
        v-if="a.type === 'set_status'"
        :model-value="typeof a.status === 'string' && a.status ? a.status : null"
        :options="statusOptions"
        label="Estado"
        variant="inline"
        placeholder="Elige un estado"
        @update:model-value="a.status = $event"
      />
      <SelectMenu
        v-else-if="a.type === 'set_priority'"
        :model-value="typeof a.priority === 'number' ? a.priority : null"
        :options="priorityOptions"
        label="Prioridad"
        variant="inline"
        @update:model-value="a.priority = $event"
      />
      <SelectMenu
        v-else-if="a.type === 'add_assignee'"
        :model-value="typeof a.user === 'string' ? a.user : null"
        :options="actionAssigneeOptions"
        label="Persona"
        variant="inline"
        @update:model-value="a.user = $event"
      />
      <input v-else-if="a.type === 'add_tag'" v-model="a.tag" placeholder="etiqueta" aria-label="Etiqueta" />
      <template v-else-if="a.type === 'set_due_in_days'">
        <input v-model.number="a.days" type="number" min="0" max="3650" style="width: 80px" aria-label="Días" /><span class="muted">días</span>
      </template>
      <SelectMenu
        v-else-if="a.type === 'move_to_list'"
        :model-value="typeof a.list_id === 'number' ? a.list_id : null"
        :options="listOptions"
        label="Lista"
        variant="inline"
        placeholder="Elige una lista"
        @update:model-value="a.list_id = $event"
      />
      <input v-else-if="a.type === 'add_comment'" v-model="a.body" placeholder="Texto ({title} = título de la tarea)" style="flex: 1" aria-label="Comentario" />
      <input v-else-if="a.type === 'create_subtask'" v-model="a.title" placeholder="Título" style="flex: 1" aria-label="Título" />
      <template v-else-if="a.type === 'create_task'">
        <input v-model="a.title" placeholder="Título ({fecha} = fecha de hoy)" style="flex: 1" aria-label="Título" />
        <span class="muted">vence en</span>
        <input v-model.number="a.due_in_days" type="number" min="0" max="3650" style="width: 70px" aria-label="Días hasta el vencimiento" />
        <span class="muted">días</span>
      </template>
      <template v-else-if="a.type === 'set_field'">
        <SelectMenu
          :model-value="typeof a.field === 'string' && a.field ? a.field : null"
          :options="fieldOptions"
          label="Campo"
          variant="inline"
          placeholder="Elige un campo"
          @update:model-value="a.field = $event"
        />
        <input v-model="a.value" placeholder="Valor" aria-label="Valor" />
      </template>
      <button v-if="draft.actions.length > 1" type="button" class="icon-btn danger" title="Quitar acción" @click="draft.actions.splice(i, 1)">
        <X :size="14" />
      </button>
    </div>
    <button type="button" class="add-inline" @click="draft.actions.push(ACTIONS[0]!.blank())"><Plus :size="14" />Acción</button>

    <p class="auto-summary muted" style="margin-top: 14px">{{ preview }}</p>
  </FormDialog>
</template>
