<script setup lang="ts">
// Página de un doc: título, editor con guardado automático y tareas mencionadas.
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate, useRoute, useRouter } from 'vue-router'
import { Check, FileText, Loader, Trash2 } from '@lucide/vue'
import DocEditor from '@/components/docs/DocEditor.vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import { confirmDelete } from '@/composables/dialog'
import { useTaskNav } from '@/composables/navigation'
import { guard } from '@/composables/toast'
import { api } from '@/lib/api'
import { fmtDateTime } from '@/lib/format'
import type { Doc } from '@/lib/types'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const route = useRoute()
const router = useRouter()
const { openTask } = useTaskNav()

const doc = ref<Doc | null>(null)
const title = ref('')
const missing = ref(false)
/** Cambios pendientes de guardar. */
let pending: { title?: string; content?: Record<string, unknown> } = {}
let saveTimer: ReturnType<typeof setTimeout> | undefined
const saving = ref(false)
const dirty = ref(false)

const docId = computed(() => Number(route.params.docId))
const space = computed(() => (doc.value ? ws.findSpace(doc.value.space_id) : null))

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

// Cambios de fuera (un agente, otra ventana): se recarga si no hay nada pendiente.
watch(
  () => ws.remoteTick,
  async () => {
    if (dirty.value || saving.value || !doc.value) return
    const d = await api.doc(doc.value.id).catch(() => null)
    if (d && !dirty.value && d.updated_at !== doc.value.updated_at) {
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
    // Se conserva el contenido local (puede haber cambiado mientras se guardaba).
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

function onContent(content: Record<string, unknown>) {
  if (doc.value) doc.value.content = content
  schedule({ content })
}

function onTitle() {
  const t = title.value.trim()
  if (t && t !== doc.value?.title) schedule({ title: t })
}

async function remove() {
  if (!doc.value) return
  if (!(await confirmDelete(`¿Eliminar el doc «${doc.value.title}»?`, 'No se puede deshacer.'))) return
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
  <header id="header">
    <div id="crumbs">
      <template v-if="doc && space">
        <AvatarBadge :name="space.name" :color="space.color" />
        <RouterLink class="muted" :to="{ name: 'space', params: { spaceId: space.id } }">{{ space.name }}</RouterLink>
        <span class="sep">/</span>
        <span class="list-name"><FileText :size="16" />{{ doc.title }}</span>
      </template>
      <div class="spacer" />
      <span v-if="doc" class="muted small save-state">
        <template v-if="saving || dirty"><Loader :size="13" />Guardando…</template>
        <template v-else><Check :size="13" />Guardado</template>
      </span>
      <button v-if="doc" class="icon-btn danger" title="Eliminar doc" @click="remove"><Trash2 :size="15" /></button>
    </div>
  </header>
  <section id="content">
    <div v-if="missing" class="empty">
      <h2>No se encuentra el doc</h2>
      <p>Puede que se haya eliminado o que no tengas acceso.</p>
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
      <DocEditor :content="doc.content" :space-id="doc.space_id" @change="onContent" @open-task="openTask" />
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
