<script setup lang="ts">
// Automatizaciones del espacio: lista con interruptor y editor «cuando… si… entonces…».
import { computed, ref, watch } from 'vue'
import { Pencil, Plus, Trash2, X, Zap } from '@lucide/vue'
import FormDialog from '@/components/ui/FormDialog.vue'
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

function changeConditionField(c: Condition) {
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

async function toggle(a: Automation) {
  const saved = await guard(() => api.updateAutomation(a.id, { enabled: !a.enabled }))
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
          <Zap :size="15" :color="a.enabled ? '#f5a524' : undefined" />{{ a.name }}
          <span class="row-actions">
            <button class="icon-btn" title="Editar" @click="edit(a)"><Pencil :size="14" /></button>
            <button class="icon-btn danger" title="Eliminar" @click="remove(a)"><Trash2 :size="14" /></button>
          </span>
          <input type="checkbox" class="switch" :checked="a.enabled" :title="a.enabled ? 'Activa' : 'Pausada'" @change="toggle(a)" />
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
    </div>
  </div>

  <FormDialog v-if="draft" :title="draft.id === null ? 'Nueva automatización' : 'Editar automatización'" wide @close="draft = null" @submit="save">
    <div class="form-grid">
      <label for="au-name">Nombre</label>
      <input id="au-name" v-model="draft.name" placeholder="Ej.: Asignar urgentes" />
      <label for="au-list">Ámbito</label>
      <select id="au-list" v-model="draft.list_id">
        <option :value="null">Todo el espacio</option>
        <option v-for="l in space?.lists ?? []" :key="l.id" :value="l.id">{{ l.name }}</option>
      </select>
    </div>

    <div class="section-title">Cuando…</div>
    <div class="rule">
      <select :value="draft.trigger.event" aria-label="Disparador" @change="changeEvent(($event.target as HTMLSelectElement).value)">
        <option v-for="e in EVENTS" :key="e.value" :value="e.value">{{ e.label }}</option>
      </select>
      <template v-if="draft.trigger.event === 'due_date_arrives'">
        <input v-model.number="dueDays" type="number" min="0" max="365" style="width: 70px" aria-label="Días" />
        <span class="muted">días</span>
        <select v-model="dueDir" aria-label="Antes o después">
          <option value="before">antes</option>
          <option value="after">después</option>
        </select>
        <span class="muted">(0 = ese día), a las</span>
        <TimeInput v-model="draft.trigger.at" label="Hora" />
      </template>
      <template v-if="draft.trigger.event === 'schedule'">
        <select :value="draft.trigger.every" aria-label="Frecuencia" @change="changeEvery(($event.target as HTMLSelectElement).value)">
          <option value="day">cada día</option>
          <option value="week">cada semana</option>
          <option value="month">cada mes</option>
          <option value="once">una vez</option>
        </select>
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
        <select v-model="draft.trigger.to" aria-label="Estado nuevo">
          <option :value="undefined">cualquiera</option>
          <option v-for="s in statusNames" :key="s" :value="s">{{ s }}</option>
        </select>
      </template>
      <template v-else-if="toFor === 'priority'">
        <span class="muted">a</span>
        <select v-model="draft.trigger.to" aria-label="Prioridad nueva">
          <option :value="undefined">cualquiera</option>
          <option v-for="p in PRIORITIES" :key="p.value" :value="p.value">{{ p.label }}</option>
        </select>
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
      <select v-model="c.field" aria-label="Campo" @change="changeConditionField(c)">
        <option v-for="f in CONDITION_FIELDS" :key="f.value" :value="f.value">{{ f.label }}</option>
        <option v-for="f in space?.fields ?? []" :key="f.id" :value="`cf:${f.name}`">{{ f.name }}</option>
      </select>
      <select v-model="c.op" aria-label="Operador">
        <option v-for="o in opsFor(c.field)" :key="o.value" :value="o.value">{{ o.label }}</option>
      </select>
      <template v-if="needsValue(c.op)">
        <select v-if="c.field === 'priority'" v-model="c.value" aria-label="Valor">
          <option v-for="p in PRIORITIES" :key="p.value" :value="p.value">{{ p.label }}</option>
        </select>
        <select v-else-if="c.field === 'status'" v-model="c.value" aria-label="Valor">
          <option v-for="s in statusNames" :key="s" :value="s">{{ s }}</option>
        </select>
        <select v-else-if="c.field === 'assignee'" v-model="c.value" aria-label="Valor">
          <option value="me">Mí</option>
          <option v-for="m in space?.members ?? []" :key="m.id" :value="m.username">{{ m.name }}</option>
        </select>
        <input v-else v-model="c.value" aria-label="Valor" placeholder="Valor" />
      </template>
      <button type="button" class="icon-btn danger" title="Quitar condición" @click="draft.conditions.splice(i, 1)"><X :size="14" /></button>
    </div>
    <button type="button" class="add-inline" @click="addCondition"><Plus :size="14" />Condición</button>

    <div class="section-title">Entonces…</div>
    <div v-for="(a, i) in draft.actions" :key="i" class="rule">
      <select :value="a.type" aria-label="Acción" @change="changeActionType(i, ($event.target as HTMLSelectElement).value)">
        <option v-for="x in ACTIONS" :key="x.value" :value="x.value">{{ x.label }}</option>
      </select>
      <select v-if="a.type === 'set_status'" v-model="a.status" aria-label="Estado">
        <option v-for="s in statusNames" :key="s" :value="s">{{ s }}</option>
      </select>
      <select v-else-if="a.type === 'set_priority'" v-model="a.priority" aria-label="Prioridad">
        <option v-for="p in PRIORITIES" :key="p.value" :value="p.value">{{ p.label }}</option>
      </select>
      <select v-else-if="a.type === 'add_assignee'" v-model="a.user" aria-label="Persona">
        <option value="me">Quien lo provoca</option>
        <option v-for="m in space?.members ?? []" :key="m.id" :value="m.username">{{ m.name }}</option>
      </select>
      <input v-else-if="a.type === 'add_tag'" v-model="a.tag" placeholder="etiqueta" aria-label="Etiqueta" />
      <template v-else-if="a.type === 'set_due_in_days'">
        <input v-model.number="a.days" type="number" min="0" max="3650" style="width: 80px" aria-label="Días" /><span class="muted">días</span>
      </template>
      <select v-else-if="a.type === 'move_to_list'" v-model="a.list_id" aria-label="Lista">
        <option v-for="l in space?.lists ?? []" :key="l.id" :value="l.id">{{ l.name }}</option>
      </select>
      <input v-else-if="a.type === 'add_comment'" v-model="a.body" placeholder="Texto ({title} = título de la tarea)" style="flex: 1" aria-label="Comentario" />
      <input v-else-if="a.type === 'create_subtask'" v-model="a.title" placeholder="Título" style="flex: 1" aria-label="Título" />
      <template v-else-if="a.type === 'create_task'">
        <input v-model="a.title" placeholder="Título ({fecha} = fecha de hoy)" style="flex: 1" aria-label="Título" />
        <span class="muted">vence en</span>
        <input v-model.number="a.due_in_days" type="number" min="0" max="3650" style="width: 70px" aria-label="Días hasta el vencimiento" />
        <span class="muted">días</span>
      </template>
      <template v-else-if="a.type === 'set_field'">
        <select v-model="a.field" aria-label="Campo">
          <option v-for="f in space?.fields ?? []" :key="f.id" :value="f.name">{{ f.name }}</option>
        </select>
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
