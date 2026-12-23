<script setup lang="ts">
// Docs del espacio, con búsqueda en el texto.
import { computed, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { FileText, Plus, Search } from '@lucide/vue'
import { ask } from '@/composables/dialog'
import { guard } from '@/composables/toast'
import { api } from '@/lib/api'
import { fmtDateTime } from '@/lib/format'
import type { DocSummary } from '@/lib/types'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ spaceId: number }>()
const ws = useWorkspace()
const router = useRouter()

const q = ref('')
const items = ref<DocSummary[]>([])
let timer: ReturnType<typeof setTimeout> | undefined
async function load() {
  items.value = (await guard(() => api.docs(props.spaceId, q.value.trim() || undefined))) ?? []
}
watch([() => props.spaceId, () => ws.docs], load, { immediate: true })
watch(q, () => {
  clearTimeout(timer)
  timer = setTimeout(load, 250)
})

/** En árbol (subpáginas debajo de su doc, con sangría); al buscar, tal cual. */
const rows = computed(() => {
  if (q.value.trim()) return items.value.map((d) => ({ doc: d, depth: 0 }))
  const out: { doc: DocSummary; depth: number }[] = []
  const ids = new Set(items.value.map((d) => d.id))
  const walk = (parent: number | null, depth: number) => {
    for (const d of items.value.filter((x) => (x.parent_id && ids.has(x.parent_id) ? x.parent_id : null) === parent)) {
      out.push({ doc: d, depth })
      if (depth < 20) walk(d.id, depth + 1)
    }
  }
  walk(null, 0)
  return out
})
const listName = (id: number | null | undefined) => (id ? ws.findSpace(props.spaceId)?.lists.find((l) => l.id === id)?.name : undefined)

async function create() {
  const title = await ask('Nuevo doc')
  if (!title) return
  const doc = await guard(() => ws.createDoc(props.spaceId, title))
  if (doc) void router.push({ name: 'doc', params: { docId: doc.id } })
}
</script>

<template>
  <div class="page">
    <div class="page-head">
      <label class="search"><Search :size="14" /><input v-model="q" placeholder="Buscar en los docs…" /></label>
      <div class="spacer" />
      <button class="primary" @click="create"><Plus :size="14" />Doc</button>
    </div>
    <div class="task-links" style="max-width: 760px">
      <RouterLink
        v-for="{ doc: d, depth } in rows"
        :key="d.id"
        :to="{ name: 'doc', params: { docId: d.id } }"
        class="task-link"
        :style="{ textDecoration: 'none', marginLeft: `${depth * 22}px` }"
      >
        <FileText :size="15" class="muted" />{{ d.title }}
        <span v-if="listName(d.list_id)" class="muted small">· en {{ listName(d.list_id) }}</span>
        <span class="muted small" style="margin-left: auto">
          {{ fmtDateTime(d.updated_at) }}<template v-if="d.updated_via"> · vía {{ d.updated_via }}</template>
        </span>
      </RouterLink>
    </div>
    <div v-if="!items.length" class="empty">
      <h2>{{ q ? 'Sin resultados' : 'Sin docs' }}</h2>
      <p v-if="q">Ningún doc coincide con «{{ q }}».</p>
      <p v-else>Notas, especificaciones o actas, con menciones a tareas (@). Tus agentes pueden leerlos y escribirlos en Markdown.</p>
      <button v-if="q" class="ghost" @click="q = ''">Limpiar búsqueda</button>
      <button v-else class="primary" @click="create"><Plus :size="14" />Crear el primer doc</button>
    </div>
  </div>
</template>
