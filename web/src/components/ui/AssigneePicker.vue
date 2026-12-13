<script setup lang="ts">
// Selector de responsables: avatares y, al pulsar, lista de miembros con casillas.
import { computed, ref } from 'vue'
import { UserRoundPlus } from '@lucide/vue'
import { colorFor } from '@/lib/format'
import type { Member, UserRef } from '@/lib/types'
import AssigneeStack from './AssigneeStack.vue'
import AvatarBadge from './AvatarBadge.vue'
import PopoverMenu from './PopoverMenu.vue'

const props = defineProps<{ users: UserRef[]; members: Member[]; compact?: boolean }>()
const emit = defineEmits<{ change: [ids: number[]] }>()

const open = ref(false)
const selected = computed(() => new Set(props.users.map((u) => u.id)))

function toggle(id: number) {
  const next = new Set(selected.value)
  if (!next.delete(id)) next.add(id)
  emit('change', [...next])
}
</script>

<template>
  <PopoverMenu v-model:open="open" width="240px">
    <template #trigger="{ toggle: t }">
      <button type="button" class="assignee-btn" :class="{ compact }" title="Responsables" @click.stop="t">
        <AssigneeStack v-if="users.length" :users="users" />
        <span v-else class="assignee-empty"><UserRoundPlus :size="15" /><span v-if="!compact">Asignar</span></span>
      </button>
    </template>
    <div class="menu-list" @click.stop>
      <label v-for="m in members" :key="m.id" class="menu-radio">
        <input type="checkbox" :checked="selected.has(m.id)" @change="toggle(m.id)" />
        <AvatarBadge :name="m.name" :color="colorFor(m.username)" round />
        {{ m.name }} <span class="muted small">{{ m.can_login === false ? 'sin acceso' : `@${m.username}` }}</span>
      </label>
      <p v-if="members.length === 1" class="hint pad">Cuando compartas el espacio con más personas aparecerán aquí.</p>
    </div>
  </PopoverMenu>
</template>
