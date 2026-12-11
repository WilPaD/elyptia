<script setup lang="ts">
import { ChevronDown, List as ListIcon, LogOut, Moon, Pencil, Plus, Settings, Sun, Trash2 } from '@lucide/vue'
import { useRouter } from 'vue-router'
import markDark from '@assets/mark-icon-dark.svg'
import markLight from '@assets/mark-icon-light.svg'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import { ask, confirmDelete } from '@/composables/dialog'
import { useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import type { List, SpaceTree } from '@/lib/types'
import { usePrefs } from '@/stores/prefs'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const prefs = usePrefs()
const session = useSession()
const router = useRouter()
const { goToList } = useTaskNav()

async function logout() {
  await guard(() => session.logout())
  await router.push({ name: 'login' })
}

async function addSpace() {
  const name = await ask('Nuevo espacio')
  if (!name) return
  const list = await guard(() => ws.createSpace(name))
  if (list) goToList(list.id)
}

async function addList(space: SpaceTree) {
  const name = await ask(`Nueva lista en ${space.name}`)
  if (!name) return
  const list = await guard(() => ws.createList(name, space.id))
  if (!list) return
  prefs.expandSpace(space.id)
  goToList(list.id)
}

async function renameSpace(space: SpaceTree) {
  const name = await ask('Renombrar espacio', space.name)
  if (name) await guard(() => ws.renameSpace(space.id, name))
}

async function removeSpace(space: SpaceTree) {
  if (await confirmDelete(`¿Eliminar «${space.name}»?`, 'Se borrarán todas sus listas y tareas.')) {
    await guard(() => ws.deleteSpace(space.id))
  }
}

async function renameList(list: List) {
  const name = await ask('Renombrar lista', list.name)
  if (name) await guard(() => ws.renameList(list.id, name))
}

async function removeList(list: List) {
  if (await confirmDelete(`¿Eliminar «${list.name}»?`, 'Se borrarán todas sus tareas.')) {
    await guard(() => ws.deleteList(list.id))
  }
}
</script>

<template>
  <aside id="sidebar">
    <div class="ws">
      <img class="ws-logo" :src="prefs.theme === 'dark' ? markDark : markLight" alt="" />
      <span class="ws-name">Orbita</span>
    </div>

    <div class="side-section">
      <span>Espacios</span>
      <button class="icon-btn" title="Nuevo espacio" aria-label="Nuevo espacio" @click="addSpace">
        <Plus :size="14" />
      </button>
    </div>

    <nav id="tree">
      <div
        v-for="space in ws.tree"
        :key="space.id"
        class="space"
        :class="{ collapsed: prefs.collapsedSpaces.includes(space.id) }"
      >
        <div class="space-row" @click="prefs.toggleSpace(space.id)">
          <button class="caret" aria-label="Plegar"><ChevronDown :size="14" /></button>
          <AvatarBadge :name="space.name" :color="space.color" />
          <span class="name">{{ space.name }}</span>
          <span class="row-actions" @click.stop>
            <button class="icon-btn" title="Nueva lista" @click="addList(space)"><Plus :size="14" /></button>
            <button class="icon-btn" title="Renombrar" @click="renameSpace(space)"><Pencil :size="13" /></button>
            <button class="icon-btn danger" title="Eliminar" @click="removeSpace(space)">
              <Trash2 :size="13" />
            </button>
          </span>
        </div>
        <div class="lists">
          <RouterLink
            v-for="list in space.lists"
            :key="list.id"
            :to="{ name: 'list', params: { listId: list.id } }"
            class="list-row"
            :class="{ active: list.id === ws.listId }"
          >
            <ListIcon :size="14" />
            <span class="name">{{ list.name }}</span>
            <span class="row-actions" @click.prevent.stop>
              <button class="icon-btn" title="Renombrar" @click="renameList(list)"><Pencil :size="13" /></button>
              <button class="icon-btn danger" title="Eliminar" @click="removeList(list)">
                <Trash2 :size="13" />
              </button>
            </span>
          </RouterLink>
          <div v-if="!space.lists.length" class="muted small empty-lists">Sin listas</div>
        </div>
      </div>
      <div v-if="ws.loaded && !ws.tree.length" class="muted small empty-lists">Crea tu primer espacio con +</div>
    </nav>

    <div class="side-footer">
      <RouterLink :to="{ name: 'settings' }" class="side-user" title="Ajustes">
        <AvatarBadge :name="session.user?.name ?? '?'" color="var(--accent)" round />
        <span class="side-user-name">
          <strong>{{ session.user?.name }}</strong>
          <span class="muted small">@{{ session.user?.username }}</span>
        </span>
        <Settings :size="15" class="muted" />
      </RouterLink>
      <div class="side-footer-row">
        <button class="side-btn" title="Cambiar tema" @click="prefs.toggleTheme()">
          <template v-if="prefs.theme === 'dark'"><Sun :size="15" /><span>Tema claro</span></template>
          <template v-else><Moon :size="15" /><span>Tema oscuro</span></template>
        </button>
        <button v-if="!session.local" class="side-btn narrow" title="Cerrar sesión" @click="logout">
          <LogOut :size="15" />
        </button>
      </div>
    </div>
  </aside>
</template>
