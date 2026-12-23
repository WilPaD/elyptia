<script setup lang="ts">
// Página de un doc: título, editor colaborativo (se guarda solo en el servidor) y tareas mencionadas.
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate, useRoute, useRouter } from 'vue-router'
import { Check, CloudOff, FilePlus, FileText, Loader, Trash2, Users } from '@lucide/vue'
import DocEditor from '@/components/docs/DocEditor.vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import type { SelectOption } from '@/components/ui/select'
import { ask, confirmDelete } from '@/composables/dialog'
import { useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import { api } from '@/lib/api'
import { fmtDateTime } from '@/lib/format'
import type { CollabStatus, Doc } from '@/lib/types'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const route = useRoute()
const router = useRouter()
const { openTask } = useTaskNav()
const session = useSession()
const collab = ref<CollabStatus>({ state: 'connecting', others: [] })

const doc = ref<Doc | null>(null)
const title = ref('')
const missing = ref(false)
/** Cambios del título pendientes de guardar (el contenido va por el editor colaborativo). */
let pending: { title?: string } = {}
let saveTimer: ReturnType<typeof setTimeout> | undefined
const saving = ref(false)
const dirty = ref(false)

const docId = computed(() => Number(route.params.docId))
const space = computed(() => (doc.value ? ws.findSpace(doc.value.space_id) : null))
const docListOptions = computed<SelectOption[]>(() => {
  const s = space.value
  if (!s) return []
  return [
    { value: null, label: `el espacio ${s.name}` },
    ...s.lists.map((l) => ({ value: l.id, label: `la lista ${l.name}` })),
  ]
})
/** Docs padre, del más alto al inmediato. */
const ancestors = computed(() => {
  const out: { id: number; title: string }[] = []
  let p = doc.value?.parent_id ?? null
  while (p !== null && out.length < 20) {
    const d = ws.docs.find((x) => x.id === p)
    if (!d) break
    out.unshift({ id: d.id, title: d.title })
    p = d.parent_id ?? null
  }
  return out
})
const subpages = computed(() => (doc.value ? ws.docsIn(doc.value.space_id, { parent: doc.value.id }) : []))
const listOfDoc = computed(() => space.value?.lists.find((l) => l.id === doc.value?.list_id) ?? null)

async function addSubpage() {
  if (!doc.value) return
  const title = await ask(`Nueva subpágina de «${doc.value.title}»`)
  if (!title) return
  const created = await guard(() => ws.createDoc(doc.value!.space_id, title, { parent_id: doc.value!.id }))
  if (created) void router.push({ name: 'doc', params: { docId: created.id } })
}

/** Mover un doc de primer nivel a una lista (o sacarlo). */
async function moveToList(listId: number | null) {
  if (!doc.value) return
  const updated = await guard(() => api.updateDoc(doc.value!.id, { list_id: listId }))
  if (updated) {
    doc.value = { ...doc.value, list_id: updated.list_id }
    void ws.loadDocs()
  }
}

async function load(id: number) {
  missing.value = false
  const d = await guard(() => api.doc(id))
  if (!d) {
    missing.value = true
    doc.value = null
    return
  }
  doc.value = d
  title.value = d.title
}

watch(docId, (id) => void load(id), { immediate: true })

// Cambios de fuera: título, quién editó y tareas mencionadas (el texto llega en vivo al editor).
watch(
  () => ws.remoteTick,
  async () => {
    if (dirty.value || saving.value || !doc.value) return
    const d = await api.doc(doc.value.id).catch(() => null)
    if (d && !dirty.value && d.id === doc.value.id && d.updated_at !== doc.value.updated_at) {
      doc.value = d
      title.value = d.title
    }
  },
)

async function flush() {
  clearTimeout(saveTimer)
  if (!doc.value || !Object.keys(pending).length) return
  const patch = pending
  pending = {}
  saving.value = true
  const updated = await guard(() => api.updateDoc(doc.value!.id, patch))
  saving.value = false
  dirty.value = Object.keys(pending).length > 0
  if (updated && doc.value?.id === updated.id) {
    doc.value = { ...updated, content: doc.value.content }
    if (patch.title) void ws.loadDocs()
    void ws.settle()
  }
}

function schedule(change: typeof pending) {
  pending = { ...pending, ...change }
  dirty.value = true
  clearTimeout(saveTimer)
  saveTimer = setTimeout(() => void flush(), 700)
}

function onTitle() {
  const t = title.value.trim()
  if (t && t !== doc.value?.title) schedule({ title: t })
}

async function remove() {
  if (!doc.value) return
  const n = subpages.value.length
  const extra = n ? ` También se eliminan sus ${n === 1 ? 'subpágina' : `${n} subpáginas`} (y las de estas).` : ''
  if (!(await confirmDelete(`¿Eliminar el doc «${doc.value.title}»?`, `No se puede deshacer.${extra}`))) return
  pending = {}
  clearTimeout(saveTimer)
  await guard(() => ws.deleteDoc(doc.value!.id))
  doc.value = null
  void router.push({ name: 'home' })
}

onBeforeRouteUpdate(flush)
onBeforeRouteLeave(flush)
onBeforeUnmount(() => void flush())
// Guardar antes de cerrar la pestaña.
const beforeUnload = (e: BeforeUnloadEvent) => {
  if (dirty.value) {
    void flush()
    e.preventDefault()
  }
}
window.addEventListener('beforeunload', beforeUnload)
onBeforeUnmount(() => window.removeEventListener('beforeunload', beforeUnload))
</script>

<template>
  <header id="header" data-tauri-drag-region="deep">
    <div id="crumbs">
      <template v-if="doc && space">
        <AvatarBadge :name="space.name" :color="space.color" />
        <RouterLink class="muted" :to="{ name: 'space', params: { spaceId: space.id } }">{{ space.name }}</RouterLink>
        <span class="sep">/</span>
        <template v-if="listOfDoc">
          <RouterLink class="muted" :to="{ name: 'list', params: { listId: listOfDoc.id } }">{{ listOfDoc.name }}</RouterLink>
          <span class="sep">/</span>
        </template>
        <template v-for="a in ancestors" :key="a.id">
          <RouterLink class="muted" :to="{ name: 'doc', params: { docId: a.id } }">{{ a.title }}</RouterLink>
          <span class="sep">/</span>
        </template>
        <span class="list-name"><FileText :size="16" />{{ doc.title }}</span>
      </template>
      <div class="spacer" />
      <span v-if="doc" class="muted small save-state">
        <template v-if="saving || dirty"><Loader :size="13" />Guardando…</template>
        <span v-else-if="collab.state === 'offline'" class="collab-state offline" title="Puedes seguir escribiendo: se guarda en este dispositivo y se envía al servidor cuando vuelva la conexión"><CloudOff :size="13" />Sin conexión: guardado en este dispositivo</span>
        <span v-else-if="collab.state === 'readonly'" class="collab-state offline" title="Este doc no se había abierto en este dispositivo con la versión actual: ábrelo una vez con conexión para poder editarlo sin ella"><CloudOff :size="13" />Sin conexión: solo lectura</span>
        <template v-else-if="collab.state === 'connecting'"><Loader :size="13" />Conectando…</template>
        <template v-else><Check :size="13" />Guardado</template>
      </span>
      <span v-if="collab.others.length" class="muted small collab-state" :title="`También editando: ${collab.others.join(', ')}`">
        <Users :size="13" />{{ collab.others.length === 1 ? collab.others[0] : `${collab.others.length} personas` }}
      </span>
      <button v-if="doc" class="icon-btn danger" title="Eliminar doc" @click="remove"><Trash2 :size="15" /></button>
    </div>
  </header>
  <section id="content">
    <div v-if="missing" class="empty">
      <h2>No se encuentra el doc</h2>
      <p>Puede que se haya eliminado o que no tengas acceso.</p>
      <button class="primary" @click="router.push({ name: 'home' })">Volver al inicio</button>
    </div>
    <article v-else-if="doc" :key="doc.id" class="doc-page">
      <input
        v-model="title"
        class="doc-title"
        placeholder="Sin título"
        aria-label="Título del doc"
        @input="onTitle"
        @keydown.enter.prevent="($event.target as HTMLInputElement).blur()"
      />
      <div class="doc-meta">
        <span>Editado {{ fmtDateTime(doc.updated_at) }}<template v-if="doc.updated_by_name"> por {{ doc.updated_by_name }}</template></span>
        <span v-if="doc.updated_via" class="via">vía {{ doc.updated_via }}</span>
      </div>
      <DocEditor
        :doc-id="doc.id"
        :content="doc.content"
        :space-id="doc.space_id"
        :user="session.user"
        :ystate="doc.ystate"
        :yepoch="doc.yepoch"
        @status="collab = $event"
        @open-task="openTask"
      />
      <div class="doc-subpages">
        <div class="section-title">
          Subpáginas
          <button class="add-inline" @click="addSubpage"><FilePlus :size="14" />Subpágina</button>
        </div>
        <div v-if="subpages.length" class="task-links">
          <RouterLink v-for="s in subpages" :key="s.id" :to="{ name: 'doc', params: { docId: s.id } }" class="task-link" style="text-decoration: none">
            <FileText :size="15" class="muted" />{{ s.title }}
          </RouterLink>
        </div>
        <div v-if="!doc.parent_id && space" class="doc-place muted small">
          <span>Está en</span>
          <SelectMenu
            :model-value="doc.list_id"
            :options="docListOptions"
            label="Lista del doc"
            variant="inline"
            @update:model-value="moveToList($event === null || $event === undefined ? null : Number($event))"
          />
        </div>
      </div>
      <div v-if="doc.mentions.length" class="doc-mentions">
        <div class="section-title">Tareas mencionadas</div>
        <div class="task-links">
          <button v-for="t in doc.mentions" :key="t.id" class="task-link" :class="{ done: t.is_done }" @click="openTask(t.id)">
            <span class="dot" :style="{ background: t.status_color }" />{{ t.title }}
            <span class="muted small" style="margin-left: auto">{{ t.status_name }}</span>
          </button>
        </div>
      </div>
    </article>
  </section>
</template>
