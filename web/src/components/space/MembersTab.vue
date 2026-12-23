<script setup lang="ts">
// Miembros del espacio: roles, quitar, añadir por usuario e invitar por enlace (también para que
// una persona importada reclame su cuenta).
import { computed, ref, watch } from 'vue'
import { Copy, Link2, LogOut, Trash2, UserPlus, X } from '@lucide/vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import type { SelectOption } from '@/components/ui/select'
import { confirmDelete } from '@/composables/dialog'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import { colorFor, fmtDateTime } from '@/lib/format'
import type { Invite, Member } from '@/lib/types'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ spaceId: number }>()
const ws = useWorkspace()
const session = useSession()

const space = computed(() => ws.findSpace(props.spaceId))
const isOwner = computed(() => space.value?.role === 'owner')
const members = ref<Member[]>([])
const invites = ref<Invite[]>([])
const username = ref('')
const newRole = ref<'editor' | 'owner'>('editor')
const memberRoleOptions: SelectOption[] = [
  { value: 'owner', label: 'Propietario' },
  { value: 'editor', label: 'Editor' },
]
const inviteRoleOptions: SelectOption[] = [
  { value: 'editor', label: 'Como editor' },
  { value: 'owner', label: 'Como propietario' },
]
/** Último enlace creado (solo se ve al crearlo). */
const link = ref<{ url: string; for: string | null } | null>(null)

async function load() {
  members.value = (await guard(() => api.members(props.spaceId))) ?? []
  invites.value = isOwner.value ? ((await guard(() => api.invites(props.spaceId))) ?? []) : []
}
watch([() => props.spaceId, isOwner], load, { immediate: true })

const people = computed(() => members.value.filter((m) => m.can_login !== false))
const placeholders = computed(() => members.value.filter((m) => m.can_login === false))
const owners = computed(() => members.value.filter((m) => m.role === 'owner').length)

async function changeRole(m: Member, role: string) {
  await guard(() => api.setMemberRole(props.spaceId, m.id, role))
  // Con error (p. ej. el último propietario) también: el selector vuelve a su valor.
  await load()
}

async function remove(m: Member) {
  const me = m.id === session.user?.id
  const ok = await confirmDelete(
    me ? `¿Salir del espacio «${space.value?.name}»?` : `¿Quitar a ${m.name} del espacio?`,
    me ? 'Dejarás de verlo. Para volver necesitarás otra invitación.' : 'Sus tareas siguen como están, pero dejará de ver el espacio.',
  )
  if (!ok) return
  await guard(() => api.removeMember(props.spaceId, m.id))
  if (me) {
    await ws.loadTree()
    return
  }
  await load()
}

async function add() {
  const u = username.value.trim()
  if (!u) return
  const m = await guard(() => api.addMember(props.spaceId, { username: u, role: newRole.value }))
  if (!m) return
  username.value = ''
  toast(`${m.name} ya está en el espacio`)
  await load()
}

async function invite(person?: Member) {
  const r = await guard(() => api.createInvite(props.spaceId, { role: person ? 'editor' : newRole.value, person_id: person?.id }))
  if (!r) return
  link.value = { url: `${location.origin}/invitar/${r.token}`, for: person?.name ?? null }
  await load()
}

async function copyLink() {
  if (!link.value) return
  try {
    await navigator.clipboard.writeText(link.value.url)
    toast('Enlace copiado')
  } catch {
    toast('No se pudo copiar: selecciónalo y cópialo a mano', 'error')
  }
}

async function revoke(i: Invite) {
  await guard(() => api.revokeInvite(i.id))
  await load()
}
</script>

<template>
  <div class="page" style="max-width: 760px">
    <p class="muted" style="margin-top: 0">
      Los <strong>propietarios</strong> gestionan el espacio y su equipo; los <strong>editores</strong> trabajan con todo
      lo demás. Las personas sin acceso vienen de otra herramienta (ClickUp, un CSV…): aparecen en las tareas, pero no
      pueden entrar hasta que reclamen su cuenta.
    </p>

    <section class="card-section">
      <h2>Miembros</h2>
      <div v-for="m in people" :key="m.id" class="member-row">
        <AvatarBadge :name="m.name" :color="colorFor(m.username)" round />
        <span class="member-name">{{ m.name }} <span class="muted small">@{{ m.username }}</span></span>
        <SelectMenu
          v-if="isOwner"
          :model-value="m.role"
          :options="memberRoleOptions"
          label="Rol"
          variant="inline"
          :disabled="m.role === 'owner' && owners <= 1"
          :title="m.role === 'owner' && owners <= 1 ? 'El espacio necesita al menos un propietario' : undefined"
          @update:model-value="changeRole(m, String($event))"
        />
        <span v-else class="muted small">{{ m.role === 'owner' ? 'Propietario' : 'Editor' }}</span>
        <button
          v-if="m.id === session.user?.id"
          class="icon-btn"
          title="Salir del espacio"
          :disabled="m.role === 'owner' && owners <= 1"
          @click="remove(m)"
        >
          <LogOut :size="14" />
        </button>
        <button v-else-if="isOwner" class="icon-btn danger" title="Quitar del espacio" @click="remove(m)"><Trash2 :size="14" /></button>
      </div>
    </section>

    <section v-if="placeholders.length" class="card-section">
      <h2>Personas sin acceso</h2>
      <div v-for="m in placeholders" :key="m.id" class="member-row">
        <AvatarBadge :name="m.name" :color="colorFor(m.username)" round />
        <span class="member-name">{{ m.name }} <span class="muted small">sin acceso</span></span>
        <button v-if="isOwner" class="ghost" @click="invite(m)"><Link2 :size="14" />Invitar a reclamar su cuenta</button>
      </div>
    </section>

    <section v-if="isOwner" class="card-section">
      <h2>Invitar</h2>
      <div class="member-add">
        <SelectMenu
          :model-value="newRole"
          :options="inviteRoleOptions"
          label="Rol de quien entra"
          variant="inline"
          @update:model-value="newRole = String($event) as 'editor' | 'owner'"
        />
        <button class="primary" @click="invite()"><Link2 :size="14" />Crear enlace de invitación</button>
      </div>
      <div v-if="link" class="invite-link">
        <p class="small" style="margin: 0 0 6px">
          {{ link.for ? `Enlace para que ${link.for} reclame su cuenta` : 'Enlace de invitación' }} (un solo uso; caduca en 7 días).
          Envíalo por un canal de confianza: solo se muestra ahora.
        </p>
        <div class="member-add">
          <input :value="link.url" readonly aria-label="Enlace" @focus="($event.target as HTMLInputElement).select()" />
          <button class="ghost" @click="copyLink"><Copy :size="14" />Copiar</button>
          <button class="icon-btn" title="Cerrar" @click="link = null"><X :size="14" /></button>
        </div>
      </div>
      <div class="member-add" style="margin-top: 12px">
        <input v-model="username" placeholder="Usuario de alguien que ya tiene cuenta aquí" aria-label="Usuario" @keydown.enter="add" />
        <button class="ghost" :disabled="!username.trim()" @click="add"><UserPlus :size="14" />Añadir</button>
      </div>
      <template v-if="invites.length">
        <div class="section-title" style="margin-top: 16px">Invitaciones pendientes</div>
        <div v-for="i in invites" :key="i.id" class="member-row">
          <Link2 :size="14" class="muted" />
          <span class="member-name">
            {{ i.person_name ? `Para ${i.person_name}` : i.role === 'owner' ? 'Como propietario' : i.role === 'admin' ? 'Como administrador' : 'Como miembro' }}
            <span class="muted small">· caduca {{ fmtDateTime(i.expires_at) }}<template v-if="i.created_by_name"> · de {{ i.created_by_name }}</template></span>
          </span>
          <button class="icon-btn danger" title="Anular la invitación" @click="revoke(i)"><Trash2 :size="14" /></button>
        </div>
      </template>
    </section>
  </div>
</template>
