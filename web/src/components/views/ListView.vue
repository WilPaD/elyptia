<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { Ban, Calendar, ChevronDown, Flag, Plus, Repeat, Tag, UserRound } from '@lucide/vue'
import AssigneeStack from '@/components/ui/AssigneeStack.vue'
import QuickAdd from '@/components/ui/QuickAdd.vue'
import StatusDot from '@/components/ui/StatusDot.vue'
import StatusPill from '@/components/ui/StatusPill.vue'
import TaskMeta from '@/components/ui/TaskMeta.vue'
import { useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import type { List, Task } from '@/lib/types'
import { groupDefaults, groupTasks, type Group } from '@/lib/viewEngine'
import { useView } from '@/stores/view'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ list: List }>()
const ws = useWorkspace()
const view = useView()
const { openTask } = useTaskNav()

const collapsed = ref(new Set<string>())
const adders = ref<Record<string, InstanceType<typeof QuickAdd> | null>>({})

const groups = computed(() => groupTasks(view.tasks, view.config.group, view.ctx, view.config.showClosed))
const statusById = computed(() => new Map(props.list.statuses.map((s) => [s.id, s])))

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
  const defaults = groupDefaults(g.key, view.config.group)
  void guard(() => ws.createTask({ list_id: props.list.id, title, ...defaults }))
}

function toggle(task: Task) {
  void guard(() => ws.toggleDone(task, props.list.statuses))
}
</script>

<template>
  <div class="listview">
    <div v-for="g in groups" :key="g.key" class="group" :class="{ collapsed: collapsed.has(g.key) }">
      <div class="group-head">
        <button class="caret" aria-label="Plegar" @click="toggleGroup(g.key)"><ChevronDown :size="14" /></button>
        <StatusPill :name="g.label" :color="g.color ?? '#94a3b8'" />
        <span class="count">{{ g.tasks.length }}</span>
        <button class="icon-btn" title="Añadir tarea" @click="openAdder(g)"><Plus :size="14" /></button>
      </div>
      <div class="group-body">
        <div class="row head">
          <div>Nombre</div>
          <div>Responsables</div>
          <div>Fecha límite</div>
          <div>Prioridad</div>
          <div>Etiquetas</div>
        </div>
        <div
          v-for="task in g.tasks"
          :key="task.id"
          class="row task-row"
          :class="{ done: task.is_done }"
          :data-task-id="task.id"
          :data-task-title="task.title"
          :data-task-list="task.list_id"
          @click="openTask(task.id)"
        >
          <div class="cell-name">
            <StatusDot
              :color="statusById.get(task.status_id)?.color ?? task.status_color"
              :done="task.is_done"
              @toggle="toggle(task)"
            />
            <span class="name">{{ task.title }}</span>
            <span v-if="task.blocked" class="blocked-badge" title="Bloqueada por otra tarea"><Ban :size="12" /></span>
            <span v-if="task.recurrence" class="sub-badge" title="Se repite"><Repeat :size="12" /></span>
            <TaskMeta :task="task" show="subtasks" />
            <span v-if="view.config.group !== 'status'" class="row-status">
              <StatusPill :name="task.status_name" :color="task.status_color" small />
            </span>
          </div>
          <div>
            <AssigneeStack v-if="task.assignees.length" :users="task.assignees" />
            <span v-else class="empty-cell"><UserRound :size="14" /></span>
          </div>
          <div>
            <TaskMeta v-if="task.due_date" :task="task" show="due" />
            <span v-else class="empty-cell"><Calendar :size="14" /></span>
          </div>
          <div>
            <TaskMeta v-if="task.priority" :task="task" show="priority" />
            <span v-else class="empty-cell"><Flag :size="14" /></span>
          </div>
          <div>
            <TaskMeta v-if="task.tags.length" :task="task" show="tags" />
            <span v-else class="empty-cell"><Tag :size="14" /></span>
          </div>
        </div>
        <QuickAdd
          :ref="(el) => (adders[g.key] = el as InstanceType<typeof QuickAdd> | null)"
          @submit="create(g, $event)"
        />
      </div>
    </div>
  </div>
</template>
