<script setup lang="ts">
// Miembros e invitaciones del workspace activo y acceso de cada miembro a los espacios.
import { computed, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { Copy, Link2, Pencil, Trash2, UserPlus, X } from '@lucide/vue'
import AppCheckbox from '@/components/ui/AppCheckbox.vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import type { SelectOption } from '@/components/ui/select'
import { ask, confirmDelete } from '@/composables/dialog'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import { colorFor, fmtDateTime } from '@/lib/format'
import type { Group, Invite, PermissionState, WorkspaceMember, WorkspaceRole } from '@/lib/types'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const session = useSession()
const router = useRouter()

const workspace = computed(() => ws.activeWorkspace)
const isAdmin = computed(() => workspace.value?.role === 'owner' || workspace.value?.role === 'admin')
const isOwner = computed(() => workspace.value?.role === 'owner')
const workspaceRoleOptions: SelectOption[] = [
  { value: 'owner', label: 'Propietario' },
  { value: 'admin', label: 'Administrador' },
  { value: 'member', label: 'Miembro' },
]

type Section = 'general' | 'members' | 'groups' | 'permissions' | 'spaces' | 'danger'
const section = ref<Section>('general')
const SECTIONS = computed(
  () =>
    [
      { key: 'general' as Section, label: 'General' },
      { key: 'members' as Section, label: 'Miembros' },
      { key: 'groups' as Section, label: 'Grupos' },
      { key: 'permissions' as Section, label: 'Roles y permisos' },
      { key: 'spaces' as Section, label: 'Espacios' },
      { key: 'danger' as Section, label: 'Zona peligrosa', onlyOwner: true },
    ].filter((s) => !s.onlyOwner || isOwner.value),
)
watch(isOwner, (owner) => {
  if (!owner && section.value === 'danger') section.value = 'general'
})

// ---------- General y zona peligrosa ----------

const gsName = ref('')
const gsColor = ref('#14b8a6')
watch(
  workspace,
  (w) => {
    if (!w) return
    gsName.value = w.name
    gsColor.value = w.color
  },
  { immediate: true },
)

async function saveGeneral() {
  if (!workspace.value || !gsName.value.trim() || !ws.can('workspace.manage')) return
  const res = await guard(() =>
    ws.editWorkspace(workspace.value!.id, { name: gsName.value.trim(), color: gsColor.value }),
  )
  if (res) toast('Espacio de trabajo guardado')
}

async function deleteCurrentWorkspace() {
  const w = workspace.value
  if (!w || !session.user) return
  if (ws.workspaces.length <= 1) {
    toast('No puedes eliminar tu único espacio de trabajo', 'error')
    return
  }
  const ok = await confirmDelete(
    `¿Eliminar el espacio de trabajo «${w.name}»?`,
    'Se borrarán todos sus espacios, tareas, docs, paneles, miembros y permisos. Esta acción no se puede deshacer.',
  )
  if (!ok) return
  try {
    await api.deleteWorkspace(w.id)
  } catch (e) {
    toast(e instanceof Error ? e.message : String(e), 'error')
    return
  }
  toast(`Espacio de trabajo «${w.name}» eliminado`)
  await ws.initialize(session.user.id, () => false)
  void router.push({ name: 'home' })
}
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

async function onAllSpaces(m: WorkspaceMember, checked: boolean) {
  m.all_spaces = checked
  if (m.all_spaces) m.space_ids = []
  await saveAccess(m)
}

async function onSpaceToggle(m: WorkspaceMember, spaceId: number, checked: boolean) {
  m.space_ids = toggleId(m.space_ids, spaceId, checked)
  await saveAccess(m)
}

function toggleId(list: number[], id: number, on: boolean): number[] {
  return on ? [...new Set([...list, id])] : list.filter((x) => x !== id)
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

async function toggleGroupMember(g: Group, userId: number, checked: boolean) {
  const id = workspace.value?.id
  if (!id) return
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

async function onPermAll(p: PermissionState, checked: boolean) {
  p.all_members = checked
  if (p.all_members) {
    p.member_ids = []
    p.group_ids = []
  }
  await savePermission(p)
}

async function onPermMember(p: PermissionState, userId: number, checked: boolean) {
  p.member_ids = toggleId(p.member_ids, userId, checked)
  await savePermission(p)
}

async function onPermGroup(p: PermissionState, groupId: number, checked: boolean) {
  p.group_ids = toggleId(p.group_ids, groupId, checked)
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
    <div class="tabs-row" style="padding: 0; margin-bottom: 20px">
      <div class="tabs" role="tablist">
        <button
          v-for="t in SECTIONS"
          :key="t.key"
          role="tab"
          :class="{ active: section === t.key }"
          @click="section = t.key"
        >
          {{ t.label }}
        </button>
      </div>
    </div>

    <section v-if="section === 'general'" class="card-section">
      <h2>General</h2>
      <p v-if="!ws.can('workspace.manage')" class="muted">
        Solo los propietarios y administradores pueden cambiar los ajustes del espacio de trabajo.
      </p>
      <form class="form-grid" @submit.prevent="saveGeneral">
        <label>Nombre</label>
        <input v-model="gsName" required :disabled="!ws.can('workspace.manage')" />
        <label>Color</label>
        <input v-model="gsColor" type="color" :disabled="!ws.can('workspace.manage')" />
        <div />
        <div>
          <button class="primary" :disabled="!gsName.trim() || !ws.can('workspace.manage')">Guardar</button>
        </div>
      </form>
    </section>

    <section v-if="section === 'spaces'" class="card-section">
      <h2>Espacios</h2>
      <p class="muted small" style="margin-top: 0">
        Espacios incluidos en «{{ workspace?.name }}». Cada uno puede tener sus propios miembros y ajustes.
      </p>
      <div v-if="!ws.tree.length" class="muted small">Este espacio de trabajo todavía no tiene espacios.</div>
      <div v-for="s in ws.tree" :key="s.id" class="member-row">
        <AvatarBadge :name="s.name" :color="s.color" />
        <div class="member-name">
          <div><strong>{{ s.name }}</strong></div>
          <div class="muted small">{{ s.role === 'owner' ? 'Propietario' : 'Editor' }} · {{ s.lists.length }} lista(s)</div>
        </div>
        <RouterLink class="ghost" :to="{ name: 'space', params: { spaceId: s.id, tab: 'settings' } }">
          Ajustes del espacio
        </RouterLink>
      </div>
    </section>

    <section v-if="section === 'danger' && isOwner" class="card-section">
      <h2>Zona peligrosa</h2>
      <p class="muted">
        Eliminar el espacio de trabajo borra todos sus espacios, tareas, docs, paneles, miembros y
        permisos. No se puede deshacer.
      </p>
      <button
        class="primary danger"
        :disabled="ws.workspaces.length <= 1"
        :title="ws.workspaces.length <= 1 ? 'No puedes eliminar tu único espacio de trabajo' : undefined"
        @click="deleteCurrentWorkspace"
      >
        <Trash2 :size="14" />Eliminar «{{ workspace?.name }}»
      </button>
      <p v-if="ws.workspaces.length <= 1" class="muted small">
        Es tu único espacio de trabajo; crea otro antes de poder eliminar este.
      </p>
    </section>

    <section v-if="section === 'members'" class="card-section">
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
              <AppCheckbox
                size="sm"
                :model-value="m.all_spaces"
                label="Todos los espacios"
                @update:model-value="onAllSpaces(m, $event)"
              />
              <template v-if="!m.all_spaces">
                <AppCheckbox
                  v-for="s in ws.tree"
                  :key="s.id"
                  size="sm"
                  :model-value="m.space_ids.includes(s.id)"
                  :label="s.name"
                  @update:model-value="onSpaceToggle(m, s.id, $event)"
                />
              </template>
            </template>
            <span v-else class="muted small">{{ roleText(m) }}</span>
          </div>
          <div v-else class="muted small">
            {{ roleLabel(m.role) }} · {{ m.role === 'member' && !m.all_spaces ? m.space_ids.length + ' espacio(s)' : 'Todos los espacios' }}
          </div>
        </div>
        <SelectMenu
          v-if="isAdmin"
          :model-value="m.role"
          :options="workspaceRoleOptions"
          label="Rol en el workspace"
          variant="inline"
          :disabled="(m.role === 'owner' && owners <= 1) || (!isOwner && m.role === 'owner')"
          :title="!isOwner && m.role === 'owner' ? 'Solo un propietario puede cambiar a otro propietario' : undefined"
          @update:model-value="changeRole(m, String($event))"
        />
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

    <section v-if="section === 'members' && isAdmin" class="card-section">
      <h2>Añadir miembro</h2>
      <div class="member-add">
        <input
          v-model="newUsername"
          placeholder="Usuario de alguien que ya tiene cuenta aquí"
          aria-label="Usuario"
          @keydown.enter="addMember"
        />
        <SelectMenu
          :model-value="newRole"
          :options="workspaceRoleOptions"
          label="Rol"
          variant="inline"
          @update:model-value="newRole = String($event) as WorkspaceRole"
        />
        <button class="primary" :disabled="!newUsername.trim()" @click="addMember">
          <UserPlus :size="14" />Añadir
        </button>
      </div>
      <div v-if="newRole === 'member'" class="ws-access" style="margin-top: 8px">
        <AppCheckbox size="sm" :model-value="newAllSpaces" label="Todos los espacios" @update:model-value="newAllSpaces = $event" />
        <template v-if="!newAllSpaces">
          <AppCheckbox
            v-for="s in ws.tree"
            :key="s.id"
            size="sm"
            :model-value="newSpaceIds.includes(s.id)"
            :label="s.name"
            @update:model-value="newSpaceIds = toggleId(newSpaceIds, s.id, $event)"
          />
        </template>
      </div>
    </section>

    <section v-if="section === 'groups'" class="card-section">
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
            <AppCheckbox
              v-for="m in groupCandidates"
              :key="m.id"
              size="sm"
              :model-value="groupHas(g, m.id)"
              :label="m.name"
              @update:model-value="toggleGroupMember(g, m.id, $event)"
            />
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
          <AppCheckbox
            v-for="m in groupCandidates"
            :key="m.id"
            size="sm"
            :model-value="newGroupMembers.includes(m.id)"
            :label="m.name"
            @update:model-value="newGroupMembers = toggleId(newGroupMembers, m.id, $event)"
          />
        </div>
      </template>
    </section>

    <section v-if="section === 'permissions'" class="card-section">
      <h2>Roles del espacio de trabajo</h2>
      <p class="muted small" style="margin-top: 0">
        El rol de cada miembro se cambia en la pestaña <strong>Miembros</strong>.
      </p>
      <ul class="muted small">
        <li><strong>Propietario:</strong> todo el espacio de trabajo, incluidos ajustes, miembros, permisos y borrado.</li>
        <li><strong>Administrador:</strong> gestiona miembros, grupos, invitaciones, permisos y espacios.</li>
        <li><strong>Miembro:</strong> usa los espacios a los que tiene acceso; puede recibir permisos concretos abajo.</li>
      </ul>
    </section>

    <section v-if="section === 'permissions' && isAdmin" class="card-section">
      <h2>Permisos concedibles</h2>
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
              <AppCheckbox
                size="sm"
                :model-value="p.all_members"
                label="Todo el equipo"
                @update:model-value="onPermAll(p, $event)"
              />
              <template v-if="!p.all_members">
                <AppCheckbox
                  v-for="m in memberCandidates"
                  :key="m.id"
                  size="sm"
                  :model-value="p.member_ids.includes(m.id)"
                  :label="m.name"
                  @update:model-value="onPermMember(p, m.id, $event)"
                />
                <span v-if="!memberCandidates.length" class="muted small">No hay miembros sin rol administrativo.</span>
              </template>
              <template v-if="!p.all_members && groups.length">
                <span class="muted small">Grupos:</span>
                <AppCheckbox
                  v-for="g in groups"
                  :key="g.id"
                  size="sm"
                  :model-value="p.group_ids.includes(g.id)"
                  :label="g.name"
                  @update:model-value="onPermGroup(p, g.id, $event)"
                />
              </template>
            </div>
          </template>
          <div v-else class="muted small">Incluido en propietarios y administradores.</div>
        </div>
      </div>
    </section>

    <section v-if="section === 'members' && isAdmin" class="card-section">
      <h2>Invitar</h2>
      <div class="member-add">
        <SelectMenu
          :model-value="invRole"
          :options="workspaceRoleOptions"
          label="Rol de quien entra"
          variant="inline"
          @update:model-value="invRole = String($event) as WorkspaceRole"
        />
        <button class="primary" @click="invite"><Link2 :size="14" />Crear enlace de invitación</button>
      </div>
      <div v-if="invRole === 'member'" class="ws-access" style="margin-top: 8px">
        <AppCheckbox size="sm" :model-value="invAllSpaces" label="Todos los espacios" @update:model-value="invAllSpaces = $event" />
        <template v-if="!invAllSpaces">
          <AppCheckbox
            v-for="s in ws.tree"
            :key="s.id"
            size="sm"
            :model-value="invSpaceIds.includes(s.id)"
            :label="s.name"
            @update:model-value="invSpaceIds = toggleId(invSpaceIds, s.id, $event)"
          />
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
