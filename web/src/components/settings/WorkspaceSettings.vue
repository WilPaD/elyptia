<script setup lang="ts">
// Miembros e invitaciones del workspace activo y acceso de cada miembro a los espacios.
import { computed, ref, watch } from 'vue'
import { Copy, Link2, Pencil, Trash2, UserPlus, X } from '@lucide/vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import { ask, confirmDelete } from '@/composables/dialog'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import { colorFor, fmtDateTime } from '@/lib/format'
import type { Group, Invite, PermissionState, WorkspaceMember, WorkspaceRole } from '@/lib/types'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const session = useSession()

const workspace = computed(() => ws.activeWorkspace)
const isAdmin = computed(() => workspace.value?.role === 'owner' || workspace.value?.role === 'admin')
const isOwner = computed(() => workspace.value?.role === 'owner')
const members = ref<WorkspaceMember[]>([])
const invites = ref<Invite[]>([])
const permissions = ref<PermissionState[]>([])
const groups = ref<Group[]>([])
const owners = computed(() => members.value.filter((m) => m.role === 'owner').length)
const memberCandidates = computed(() => members.value.filter((m) => m.role === 'member'))
const groupCandidates = computed(() => members.value.filter((m) => m.can_login !== false))

const roleLabel = (role: string) =>
  ({ owner: 'Propietario', admin: 'Administrador', member: 'Miembro', editor: 'Editor' })[role] ?? role

async function load() {
  const id = workspace.value?.id
  if (!id) return
  members.value = (await guard(() => api.workspaceMembers(id))) ?? members.value
  invites.value = isAdmin.value ? ((await guard(() => api.workspaceInvites(id))) ?? []) : []
  permissions.value = isAdmin.value ? ((await guard(() => api.workspacePermissions(id))) ?? []) : []
  groups.value = (await guard(() => api.workspaceGroups(id))) ?? groups.value
}
watch(() => workspace.value?.id, load, { immediate: true })
watch(isAdmin, load)

// ---------- Miembros ----------

async function changeRole(m: WorkspaceMember, role: string) {
  const id = workspace.value?.id
  if (!id) return
  await guard(() => api.updateWorkspaceMember(id, m.id, { role }))
  await load()
}

async function saveAccess(m: WorkspaceMember) {
  const id = workspace.value?.id
  if (!id) return
  const updated = await guard(() =>
    api.updateWorkspaceMember(id, m.id, { all_spaces: m.all_spaces, space_ids: m.space_ids }),
  )
  if (updated) Object.assign(m, updated)
}

async function onAllSpaces(m: WorkspaceMember, e: Event) {
  m.all_spaces = (e.target as HTMLInputElement).checked
  if (m.all_spaces) m.space_ids = []
  await saveAccess(m)
}

async function onSpaceToggle(m: WorkspaceMember, spaceId: number, e: Event) {
  const checked = (e.target as HTMLInputElement).checked
  m.space_ids = checked ? [...new Set([...m.space_ids, spaceId])] : m.space_ids.filter((id) => id !== spaceId)
  await saveAccess(m)
}

async function removeMember(m: WorkspaceMember) {
  const id = workspace.value?.id
  if (!id) return
  const me = m.id === session.user?.id
  const ok = await confirmDelete(
    me ? '¿Salir del espacio de trabajo?' : `¿Quitar a ${m.name} del espacio de trabajo?`,
    me
      ? 'Dejarás de ver este espacio de trabajo y todos sus espacios.'
      : 'Sus tareas siguen como están, pero dejará de ver los espacios de este espacio de trabajo.',
  )
  if (!ok) return
  await guard(() => api.removeWorkspaceMember(id, m.id))
  if (me) {
    await ws.initialize(session.user!.id, () => false)
    return
  }
  await load()
}

const newUsername = ref('')
const newRole = ref<WorkspaceRole>('member')
const newAllSpaces = ref(true)
const newSpaceIds = ref<number[]>([])

async function addMember() {
  const id = workspace.value?.id
  const username = newUsername.value.trim()
  if (!id || !username) return
  const m = await guard(() =>
    api.addWorkspaceMember(id, {
      username,
      role: newRole.value,
      all_spaces: newRole.value !== 'member' ? true : newAllSpaces.value,
      space_ids: newRole.value === 'member' && !newAllSpaces.value ? newSpaceIds.value : [],
    }),
  )
  if (!m) return
  newUsername.value = ''
  newAllSpaces.value = true
  newSpaceIds.value = []
  toast(`${m.name} ya está en el espacio de trabajo`)
  await load()
}

// ---------- Invitaciones ----------

const invRole = ref<WorkspaceRole>('member')
const invAllSpaces = ref(true)
const invSpaceIds = ref<number[]>([])
const link = ref<{ url: string; for: string | null } | null>(null)

async function invite() {
  const id = workspace.value?.id
  if (!id) return
  const all = invRole.value !== 'member' || invAllSpaces.value
  const r = await guard(() =>
    api.createWorkspaceInvite(id, {
      role: invRole.value,
      all_spaces: all,
      space_ids: invRole.value === 'member' && !all ? invSpaceIds.value : [],
    }),
  )
  if (!r) return
  link.value = { url: `${location.origin}/invitar/${r.token}`, for: null }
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

// ---------- Grupos de usuarios ----------

const newGroupName = ref('')
const newGroupMembers = ref<number[]>([])

async function createGroup() {
  const id = workspace.value?.id
  const name = newGroupName.value.trim()
  if (!id || !name) return
  const g = await guard(() => api.createGroup(id, { name, member_ids: newGroupMembers.value }))
  if (!g) return
  newGroupName.value = ''
  newGroupMembers.value = []
  toast(`Grupo «${g.name}» creado`)
  await load()
}

async function renameGroup(g: Group) {
  const id = workspace.value?.id
  if (!id) return
  const name = await ask('Renombrar grupo', g.name)
  if (!name) return
  await guard(() => api.updateGroup(id, g.id, { name }))
  await load()
}

async function toggleGroupMember(g: Group, userId: number, e: Event) {
  const id = workspace.value?.id
  if (!id) return
  const checked = (e.target as HTMLInputElement).checked
  const ids = checked ? [...new Set([...g.members.map((m) => m.id), userId])] : g.members.map((m) => m.id).filter((x) => x !== userId)
  await guard(() => api.updateGroup(id, g.id, { member_ids: ids }))
  await load()
}

async function removeGroup(g: Group) {
  const id = workspace.value?.id
  if (!id) return
  if (!(await confirmDelete(`¿Eliminar el grupo «${g.name}»?`, 'Sus miembros no se borran; solo se elimina el grupo y los permisos concedidos a él.'))) return
  await guard(() => api.deleteGroup(id, g.id))
  await load()
}

function groupHas(g: Group, userId: number): boolean {
  return g.members.some((m) => m.id === userId)
}

// ---------- Permisos funcionales ----------

async function savePermission(p: PermissionState) {
  const id = workspace.value?.id
  if (!id) return
  const updated = await guard(() =>
    api.setWorkspacePermission(id, p.permission, {
      all_members: p.all_members,
      member_ids: p.member_ids,
      group_ids: p.group_ids,
    }),
  )
  if (updated) Object.assign(p, updated)
}

async function onPermAll(p: PermissionState, e: Event) {
  p.all_members = (e.target as HTMLInputElement).checked
  if (p.all_members) {
    p.member_ids = []
    p.group_ids = []
  }
  await savePermission(p)
}

async function onPermMember(p: PermissionState, userId: number, e: Event) {
  const checked = (e.target as HTMLInputElement).checked
  p.member_ids = checked ? [...new Set([...p.member_ids, userId])] : p.member_ids.filter((id) => id !== userId)
  await savePermission(p)
}

async function onPermGroup(p: PermissionState, groupId: number, e: Event) {
  const checked = (e.target as HTMLInputElement).checked
  p.group_ids = checked ? [...new Set([...p.group_ids, groupId])] : p.group_ids.filter((id) => id !== groupId)
  await savePermission(p)
}

function accessLabel(i: Invite): string {
  if (i.all_spaces || i.role !== 'member') return 'Todos los espacios'
  if (!i.space_names.length) return 'Sin espacios'
  return i.space_names.join(', ')
}

function roleText(m: WorkspaceMember): string {
  if (m.role !== 'member') return 'Todos los espacios'
  if (m.all_spaces) return 'Todos los espacios'
  return 'Solo los espacios marcados'
}
</script>

<template>
  <div class="page" style="max-width: 840px">
    <p class="muted" style="margin-top: 0">
      Gestiona los miembros del <strong>espacio de trabajo</strong> «{{ workspace?.name }}» y a qué espacios
      tienen acceso. Los propietarios y administradores ven todos los espacios; los miembros solo los que
      tengan asignados o si marcas «todos los espacios».
    </p>

    <section class="card-section">
      <h2>Miembros</h2>
      <div v-for="m in members" :key="m.id" class="member-row ws-member">
        <AvatarBadge :name="m.name" :color="colorFor(m.username)" round />
        <div class="member-name">
          <div>
            {{ m.name }} <span class="muted small">@{{ m.username }}</span>
            <span v-if="m.can_login === false" class="pill small">sin acceso</span>
          </div>
          <div v-if="isAdmin" class="ws-access">
            <template v-if="m.role === 'member'">
              <label class="ws-check">
                <input type="checkbox" :checked="m.all_spaces" @change="onAllSpaces(m, $event)" />
                Todos los espacios
              </label>
              <template v-if="!m.all_spaces">
                <label v-for="s in ws.tree" :key="s.id" class="ws-check">
                  <input
                    type="checkbox"
                    :checked="m.space_ids.includes(s.id)"
                    @change="onSpaceToggle(m, s.id, $event)"
                  />
                  {{ s.name }}
                </label>
              </template>
            </template>
            <span v-else class="muted small">{{ roleText(m) }}</span>
          </div>
          <div v-else class="muted small">
            {{ roleLabel(m.role) }} · {{ m.role === 'member' && !m.all_spaces ? m.space_ids.length + ' espacio(s)' : 'Todos los espacios' }}
          </div>
        </div>
        <select
          v-if="isAdmin"
          :value="m.role"
          :disabled="(m.role === 'owner' && owners <= 1) || (!isOwner && m.role === 'owner')"
          :title="!isOwner && m.role === 'owner' ? 'Solo un propietario puede cambiar a otro propietario' : undefined"
          aria-label="Rol en el workspace"
          @change="changeRole(m, ($event.target as HTMLSelectElement).value)"
        >
          <option value="owner">Propietario</option>
          <option value="admin">Administrador</option>
          <option value="member">Miembro</option>
        </select>
        <span v-else class="muted small">{{ roleLabel(m.role) }}</span>
        <button
          v-if="isAdmin"
          class="icon-btn danger"
          title="Quitar del espacio de trabajo"
          :disabled="(m.role === 'owner' && owners <= 1) || (!isOwner && m.role === 'owner')"
          @click="removeMember(m)"
        >
          <Trash2 :size="14" />
        </button>
      </div>
    </section>

    <section v-if="isAdmin" class="card-section">
      <h2>Añadir miembro</h2>
      <div class="member-add">
        <input
          v-model="newUsername"
          placeholder="Usuario de alguien que ya tiene cuenta aquí"
          aria-label="Usuario"
          @keydown.enter="addMember"
        />
        <select v-model="newRole" aria-label="Rol">
          <option value="member">Miembro</option>
          <option value="admin">Administrador</option>
          <option value="owner">Propietario</option>
        </select>
        <button class="primary" :disabled="!newUsername.trim()" @click="addMember">
          <UserPlus :size="14" />Añadir
        </button>
      </div>
      <div v-if="newRole === 'member'" class="ws-access" style="margin-top: 8px">
        <label class="ws-check">
          <input v-model="newAllSpaces" type="checkbox" />
          Todos los espacios
        </label>
        <template v-if="!newAllSpaces">
          <label v-for="s in ws.tree" :key="s.id" class="ws-check">
            <input v-model="newSpaceIds" type="checkbox" :value="s.id" />
            {{ s.name }}
          </label>
        </template>
      </div>
    </section>

    <section class="card-section">
      <h2>Grupos</h2>
      <p class="muted small" style="margin-top: 0">
        Agrupa miembros para conceder permisos por equipo (por ejemplo, «Desarrollo»). Los grupos no
        dan acceso a espacios por sí mismos.
      </p>
      <div v-if="!groups.length" class="muted small">Todavía no hay grupos.</div>
      <div v-for="g in groups" :key="g.id" class="member-row ws-member">
        <div class="member-name">
          <div>
            <strong>{{ g.name }}</strong>
            <span class="muted small">· {{ g.members.length }} miembro(s)</span>
          </div>
          <div v-if="!isAdmin" class="muted small">
            {{ g.members.map((m) => m.name).join(', ') || 'Sin miembros' }}
          </div>
          <div v-else class="ws-access">
            <label v-for="m in groupCandidates" :key="m.id" class="ws-check">
              <input
                type="checkbox"
                :checked="groupHas(g, m.id)"
                @change="toggleGroupMember(g, m.id, $event)"
              />
              {{ m.name }}
            </label>
          </div>
        </div>
        <template v-if="isAdmin">
          <button class="icon-btn" title="Renombrar grupo" @click="renameGroup(g)"><Pencil :size="14" /></button>
          <button class="icon-btn danger" title="Eliminar grupo" @click="removeGroup(g)"><Trash2 :size="14" /></button>
        </template>
      </div>
      <template v-if="isAdmin">
        <div class="member-add" style="margin-top: 12px">
          <input
            v-model="newGroupName"
            placeholder="Nombre del grupo (p. ej. Desarrollo)"
            aria-label="Nombre del grupo"
            @keydown.enter="createGroup"
          />
          <button class="primary" :disabled="!newGroupName.trim()" @click="createGroup">Crear grupo</button>
        </div>
        <div class="ws-access" style="margin-top: 8px">
          <label v-for="m in groupCandidates" :key="m.id" class="ws-check">
            <input v-model="newGroupMembers" type="checkbox" :value="m.id" />
            {{ m.name }}
          </label>
        </div>
      </template>
    </section>

    <section v-if="isAdmin" class="card-section">
      <h2>Permisos</h2>
      <p class="muted small" style="margin-top: 0">
        Los propietarios y administradores ya tienen estos permisos. Aquí puedes conceder los
        concedibles a todo el equipo o a miembros concretos.
      </p>
      <div v-for="p in permissions" :key="p.permission" class="member-row perm-row">
        <div class="member-name">
          <div><strong>{{ p.label }}</strong></div>
          <div class="muted small">{{ p.description }}</div>
          <template v-if="p.grantable">
            <div class="ws-access">
              <label class="ws-check">
                <input type="checkbox" :checked="p.all_members" @change="onPermAll(p, $event)" />
                Todo el equipo
              </label>
              <template v-if="!p.all_members">
                <label v-for="m in memberCandidates" :key="m.id" class="ws-check">
                  <input
                    type="checkbox"
                    :checked="p.member_ids.includes(m.id)"
                    @change="onPermMember(p, m.id, $event)"
                  />
                  {{ m.name }}
                </label>
                <span v-if="!memberCandidates.length" class="muted small">No hay miembros sin rol administrativo.</span>
              </template>
              <template v-if="!p.all_members && groups.length">
                <span class="muted small">Grupos:</span>
                <label v-for="g in groups" :key="g.id" class="ws-check">
                  <input
                    type="checkbox"
                    :checked="p.group_ids.includes(g.id)"
                    @change="onPermGroup(p, g.id, $event)"
                  />
                  {{ g.name }}
                </label>
              </template>
            </div>
          </template>
          <div v-else class="muted small">Incluido en propietarios y administradores.</div>
        </div>
      </div>
    </section>

    <section v-if="isAdmin" class="card-section">
      <h2>Invitar</h2>
      <div class="member-add">
        <select v-model="invRole" aria-label="Rol de quien entra">
          <option value="member">Como miembro</option>
          <option value="admin">Como administrador</option>
          <option value="owner">Como propietario</option>
        </select>
        <button class="primary" @click="invite"><Link2 :size="14" />Crear enlace de invitación</button>
      </div>
      <div v-if="invRole === 'member'" class="ws-access" style="margin-top: 8px">
        <label class="ws-check">
          <input v-model="invAllSpaces" type="checkbox" />
          Todos los espacios
        </label>
        <template v-if="!invAllSpaces">
          <label v-for="s in ws.tree" :key="s.id" class="ws-check">
            <input v-model="invSpaceIds" type="checkbox" :value="s.id" />
            {{ s.name }}
          </label>
        </template>
      </div>
      <div v-if="link" class="invite-link">
        <p class="small" style="margin: 0 0 6px">
          Enlace de invitación (un solo uso; caduca en 7 días). Envíalo por un canal de confianza: solo se
          muestra ahora.
        </p>
        <div class="member-add">
          <input :value="link.url" readonly aria-label="Enlace" @focus="($event.target as HTMLInputElement).select()" />
          <button class="ghost" @click="copyLink"><Copy :size="14" />Copiar</button>
          <button class="icon-btn" title="Cerrar" @click="link = null"><X :size="14" /></button>
        </div>
      </div>
      <template v-if="invites.length">
        <div class="section-title" style="margin-top: 16px">Invitaciones pendientes</div>
        <div v-for="i in invites" :key="i.id" class="member-row">
          <Link2 :size="14" class="muted" />
          <span class="member-name">
            {{ i.person_name ? `Para ${i.person_name}` : `Como ${roleLabel(i.role).toLowerCase()}` }}
            <span class="muted small">
              · {{ accessLabel(i) }} · caduca {{ fmtDateTime(i.expires_at) }}<template v-if="i.created_by_name"> · de {{ i.created_by_name }}</template>
            </span>
          </span>
          <button class="icon-btn danger" title="Anular la invitación" @click="revoke(i)"><Trash2 :size="14" /></button>
        </div>
      </template>
    </section>
  </div>
</template>
