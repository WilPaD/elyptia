<script setup lang="ts">
// Plantillas del espacio. Se guardan desde una tarea («Guardar como plantilla») o desde una lista.
import { computed, ref, watch } from 'vue'
import { CopyPlus, List as ListIcon, SquareCheck, Trash2 } from '@lucide/vue'
import FormDialog from '@/components/ui/FormDialog.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import type { SelectOption } from '@/components/ui/select'
import { confirmDelete, ask } from '@/composables/dialog'
import { useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import { api } from '@/lib/api'
import { fmtDateTime } from '@/lib/format'
import type { Template } from '@/lib/types'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ spaceId: number }>()
const ws = useWorkspace()
const { openTask, goToList } = useTaskNav()
const space = computed(() => ws.findSpace(props.spaceId))
const listOptions = computed<SelectOption[]>(() =>
  (space.value?.lists ?? []).map((l) => ({ value: l.id, label: l.name })),
)
const folderOptions = computed<SelectOption[]>(() => [
  { value: null, label: 'Sin carpeta' },
  ...(space.value?.folders ?? []).map((f) => ({ value: f.id, label: f.name })),
])

const items = ref<Template[]>([])
async function load() {
  items.value = (await guard(() => api.templates(props.spaceId))) ?? []
}
watch([() => props.spaceId, () => ws.remoteTick], load, { immediate: true })

const summary = (t: Template) => {
  if (t.kind === 'list') {
    const n = (t.data.tasks as unknown[] | undefined)?.length ?? 0
    const s = (t.data.statuses as unknown[] | undefined)?.length ?? 0
    return `${n} ${n === 1 ? 'tarea' : 'tareas'} · ${s} estados`
  }
  const n = (t.data.subtasks as unknown[] | undefined)?.length ?? 0
  return n ? `${n} ${n === 1 ? 'subtarea' : 'subtareas'}` : 'Sin subtareas'
}

// ---------- Usar ----------
const using = ref<{ tpl: Template; name: string; list_id: number | null; folder_id: number | null } | null>(null)

function use(t: Template) {
  using.value = {
    tpl: t,
    name: t.kind === 'task' ? String(t.data.title ?? t.name) : t.name,
    list_id: ws.current?.space.id === props.spaceId ? ws.current.list.id : (space.value?.lists[0]?.id ?? null),
    folder_id: null,
  }
}

async function apply() {
  const u = using.value
  if (!u) return
  if (u.tpl.kind === 'task') {
    if (!u.list_id) return
    const task = await guard(() => api.applyTemplate(u.tpl.id, { list_id: u.list_id!, name: u.name }))
    using.value = null
    if (task) {
      await ws.loadTasks()
      openTask(task.id)
    }
  } else {
    const list = await guard(() => api.applyTemplate(u.tpl.id, { space_id: props.spaceId, folder_id: u.folder_id, name: u.name }))
    using.value = null
    if (list) {
      await ws.loadTree()
      goToList(list.id)
    }
  }
  void ws.settle()
}

async function remove(t: Template) {
  if (!(await confirmDelete(`¿Eliminar la plantilla «${t.name}»?`, 'Lo creado con ella no se borra.'))) return
  await guard(() => api.deleteTemplate(t.id))
  await load()
}

/** Lleva a una lista para guardar tareas o la lista entera como plantilla. */
async function openList() {
  const list = space.value?.lists[0]
  if (list) {
    goToList(list.id)
    return
  }
  const name = await ask('Nueva lista')
  if (!name) return
  const created = await guard(() => ws.createList(name, props.spaceId))
  if (created) goToList(created.id)
}
</script>

<template>
  <div class="page">
    <p class="muted" style="margin-top: 0; max-width: 680px">
      Guarda una tarea (con sus subtareas) desde su menú «Guardar como plantilla», o una lista entera (estados y tareas)
      desde el menú de la lista en la barra lateral. Después úsalas aquí para crear copias.
    </p>
    <div class="cards">
      <section v-for="t in items" :key="t.id" class="wcard">
        <div class="wcard-head">
          <SquareCheck v-if="t.kind === 'task'" :size="15" /><ListIcon v-else :size="15" />{{ t.name }}
          <span class="row-actions">
            <button class="icon-btn danger" title="Eliminar plantilla" @click="remove(t)"><Trash2 :size="14" /></button>
          </span>
        </div>
        <p class="muted small" style="margin: 0 0 12px">
          {{ t.kind === 'task' ? 'Tarea' : 'Lista' }} · {{ summary(t) }} · {{ fmtDateTime(t.created_at) }}
        </p>
        <button class="ghost" @click="use(t)"><CopyPlus :size="14" />Usar plantilla</button>
      </section>
    </div>
    <div v-if="!items.length" class="empty">
      <h2>Sin plantillas</h2>
      <p>Útiles para procesos que se repiten: altas de clientes, lanzamientos, checklists… Abre una lista y guárdala (o una tarea) como plantilla desde su menú.</p>
      <button class="primary" @click="openList"><ListIcon :size="14" />{{ space?.lists.length ? 'Abrir una lista' : 'Crear una lista' }}</button>
    </div>
  </div>

  <FormDialog v-if="using" :title="`Usar «${using.tpl.name}»`" ok-label="Crear" @close="using = null" @submit="apply">
    <div class="form-grid">
      <template v-if="using.tpl.kind === 'task'">
        <label for="tp-name">Título</label><input id="tp-name" v-model="using.name" required />
        <label>Lista</label>
        <SelectMenu
          :model-value="using.list_id"
          :options="listOptions"
          label="Lista"
          @update:model-value="using.list_id = $event === null || $event === undefined ? null : Number($event)"
        />
      </template>
      <template v-else>
        <label for="tp-lname">Nombre de la lista</label><input id="tp-lname" v-model="using.name" required />
        <label>Carpeta</label>
        <SelectMenu
          :model-value="using.folder_id"
          :options="folderOptions"
          label="Carpeta"
          @update:model-value="using.folder_id = $event === null || $event === undefined ? null : Number($event)"
        />
      </template>
    </div>
  </FormDialog>
</template>
