<script setup lang="ts">
// Popover de edición rápida de una tarea (estado, prioridad y responsables) para eventos compactos.
import { computed, ref } from 'vue'
import { Flag, Maximize2, Pencil } from '@lucide/vue'
import { useFloatingMenu } from '@/composables/floatingMenu'
import { PRIORITIES } from '@/lib/format'
import type { Member, Priority, Status, Task, TaskPatch } from '@/lib/types'
import AssigneePicker from './AssigneePicker.vue'
import SelectMenu from './SelectMenu.vue'
import type { SelectOption } from './select'

const props = defineProps<{
  task: Task
  statuses: Status[]
  members: Member[]
  label?: string
}>()
const emit = defineEmits<{
  change: [patch: TaskPatch]
  open: []
}>()

const open = ref(false)
const trigger = ref<HTMLButtonElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const teleportTo = ref<HTMLElement | string>('body')
const { style } = useFloatingMenu(open, trigger, panel, {
  minWidth: 280,
  ignore: '.select-pop, .assignee-pop, .dt-pop, .tags-pop',
})

const statusOptions = computed<SelectOption[]>(() =>
  props.statuses.map((s) => ({ value: s.id, label: s.name, color: s.color })),
)
const priorityOptions: SelectOption[] = PRIORITIES.map((p) => ({
  value: p.value,
  label: p.label,
  ...(p.value ? { icon: Flag, color: p.color } : {}),
}))

function toggleOpen() {
  if (open.value) {
    open.value = false
    return
  }
  // Dentro de un <dialog> nativo el panel debería vivir ahí para quedar por encima.
  teleportTo.value = trigger.value?.closest('dialog') ?? 'body'
  open.value = true
}

function openTask() {
  open.value = false
  emit('open')
}
</script>

<template>
  <button
    ref="trigger"
    type="button"
    class="quick-edit-trigger"
    :aria-label="label ?? `Edición rápida de ${task.title}`"
    aria-haspopup="dialog"
    :aria-expanded="open"
    title="Edición rápida"
    @click.stop="toggleOpen"
    @pointerdown.stop
    @mousedown.stop
    @touchstart.stop
  >
    <slot :open="open"><Pencil :size="12" /></slot>
  </button>
  <Teleport :to="teleportTo">
    <div
      v-if="open"
      ref="panel"
      class="quick-edit-pop"
      :style="style"
      role="dialog"
      :aria-label="`Edición rápida de ${task.title}`"
      @click.stop
      @pointerdown.stop
      @mousedown.stop
      @touchstart.stop
    >
      <div class="quick-edit-head">
        <span class="quick-edit-title">{{ task.title }}</span>
      </div>
      <div class="quick-edit-grid">
        <div class="quick-edit-field">
          <span>Estado</span>
          <SelectMenu
            :model-value="task.status_id"
            :options="statusOptions"
            label="Estado"
            variant="field"
            @update:model-value="emit('change', { status_id: Number($event) })"
          />
        </div>
        <div class="quick-edit-field">
          <span>Prioridad</span>
          <SelectMenu
            :model-value="task.priority"
            :options="priorityOptions"
            label="Prioridad"
            variant="field"
            @update:model-value="emit('change', { priority: Number($event) as Priority })"
          />
        </div>
        <div class="quick-edit-field">
          <span>Responsables</span>
          <AssigneePicker :users="task.assignees" :members="members" @change="emit('change', { assignees: $event })" />
        </div>
      </div>
      <button type="button" class="quick-edit-open" @click="openTask">
        <Maximize2 :size="13" />Abrir tarea
      </button>
    </div>
  </Teleport>
</template>
