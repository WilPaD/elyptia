<script setup lang="ts">
// Selector de responsables: avatares en el botón y, al pulsar, panel flotante con buscador y miembros.
import { computed, nextTick, ref, watch } from 'vue'
import { Check, ChevronDown, Search, UserRoundPlus } from '@lucide/vue'
import { useFloatingMenu } from '@/composables/floatingMenu'
import { colorFor } from '@/lib/format'
import type { Member, UserRef } from '@/lib/types'
import AssigneeStack from './AssigneeStack.vue'
import AvatarBadge from './AvatarBadge.vue'

const props = defineProps<{ users: UserRef[]; members: Member[]; compact?: boolean }>()
const emit = defineEmits<{ change: [ids: number[]] }>()

const open = ref(false)
const query = ref('')
const trigger = ref<HTMLButtonElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const search = ref<HTMLInputElement | null>(null)
const teleportTo = ref<HTMLElement | string>('body')
const { style } = useFloatingMenu(open, trigger, panel, { minWidth: 300 })
const selected = computed(() => new Set(props.users.map((u) => u.id)))

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase()
  const list = [...props.members].sort((a, b) => a.name.localeCompare(b.name, 'es'))
  if (!q) return list
  return list.filter((m) => m.name.toLowerCase().includes(q) || m.username.toLowerCase().includes(q))
})

watch(open, async (isOpen) => {
  if (!isOpen) return
  query.value = ''
  await nextTick()
  search.value?.focus()
})

function toggleOpen() {
  if (open.value) {
    open.value = false
    return
  }
  // Dentro de un <dialog> nativo el panel debe vivir ahí para quedar por encima.
  teleportTo.value = trigger.value?.closest('dialog') ?? 'body'
  open.value = true
}

function toggle(id: number) {
  const next = new Set(selected.value)
  if (!next.delete(id)) next.add(id)
  emit('change', [...next])
}
</script>

<template>
  <button
    ref="trigger"
    type="button"
    class="assignee-btn"
    :class="{ compact, open }"
    :title="users.length ? `Responsables: ${users.map((u) => u.name).join(', ')}` : 'Asignar responsables'"
    :aria-label="users.length ? `Responsables: ${users.map((u) => u.name).join(', ')}` : 'Asignar responsables'"
    aria-haspopup="dialog"
    :aria-expanded="open"
    @click.stop="toggleOpen"
  >
    <AssigneeStack v-if="users.length" :users="users" />
    <span v-else class="assignee-empty"><UserRoundPlus :size="15" /><span v-if="!compact">Asignar</span></span>
    <ChevronDown :size="14" class="assignee-caret" />
  </button>
  <Teleport :to="teleportTo">
    <div
      v-if="open"
      ref="panel"
      class="assignee-pop assignee-picker"
      :style="style"
      role="dialog"
      aria-label="Responsables"
      @click.stop
    >
      <label class="assignee-search">
        <Search :size="14" />
        <input
          ref="search"
          v-model="query"
          type="search"
          placeholder="Buscar responsable…"
          aria-label="Buscar responsable"
          autocomplete="off"
          @keydown.esc.stop="open = false"
        />
      </label>
      <div class="assignee-list">
        <button
          v-for="m in filtered"
          :key="m.id"
          type="button"
          class="assignee-option"
          :class="{ selected: selected.has(m.id) }"
          role="checkbox"
          :aria-checked="selected.has(m.id)"
          @click="toggle(m.id)"
        >
          <AvatarBadge :name="m.name" :color="colorFor(m.username)" round />
          <span class="assignee-option-text">
            <span class="assignee-option-name">{{ m.name }}</span>
            <span class="assignee-option-user">{{ m.can_login === false ? 'sin acceso' : `@${m.username}` }}</span>
          </span>
          <span class="assignee-check" :class="{ on: selected.has(m.id) }" aria-hidden="true">
            <Check v-if="selected.has(m.id)" :size="12" />
          </span>
        </button>
        <p v-if="members.length && !filtered.length" class="assignee-hint assignee-hint-empty">
          Sin resultados para «{{ query.trim() }}».
        </p>
        <p v-if="members.length === 1 && !query.trim()" class="assignee-hint assignee-hint-note">
          Comparte el espacio para asignar a más personas.
        </p>
        <p v-if="!members.length" class="assignee-hint assignee-hint-empty">No hay miembros disponibles en este espacio.</p>
      </div>
    </div>
  </Teleport>
</template>
