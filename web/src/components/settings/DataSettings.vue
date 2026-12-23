<script setup lang="ts">
// Ajustes › Datos: exportar (JSON, CSV, Markdown) e importar (Elyptia, CSV, ClickUp).
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { CircleCheck, Download, FileUp, Loader, TriangleAlert, Upload } from '@lucide/vue'
import AppCheckbox from '@/components/ui/AppCheckbox.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import type { SelectOption } from '@/components/ui/select'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import { ROLE_LABELS, clickupMinutes, describeCounts, looksLikeElyptiaExport } from '@/lib/importing'
import type { ClickUpPreview, CsvReport, ImportJob, ImportReport } from '@/lib/types'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const session = useSession()
const router = useRouter()

// ---------- Exportar ----------
const exportSpace = ref<number | null>(null)
const exportOptions = computed<SelectOption[]>(() => [
  { value: null, label: 'Todos mis espacios' },
  ...ws.tree.map((s) => ({ value: s.id, label: s.name })),
])

// ---------- Importar un archivo ----------
type FileState =
  | { kind: 'json'; name: string; data: unknown; preview: ImportReport; result?: ImportReport }
  | { kind: 'csv'; name: string; text: string; preview: CsvReport | null; result?: CsvReport; error?: string }
const file = ref<FileState | null>(null)
const busy = ref(false)
const csvSpace = ref<number | null>(ws.tree[0]?.id ?? null)
const csvList = ref<number | null>(null)
const csvSpaceTree = computed(() => ws.tree.find((s) => s.id === csvSpace.value) ?? null)
const csvSpaceOptions = computed<SelectOption[]>(() => ws.tree.map((s) => ({ value: s.id, label: s.name })))
const csvListOptions = computed<SelectOption[]>(() => [
  { value: null, label: 'Según la columna «Lista» (crea las que falten)' },
  ...(csvSpaceTree.value?.lists ?? []).map((l) => ({ value: l.id, label: l.name })),
])
function asNullableNumber(v: unknown): number | null {
  return v === null || v === undefined || v === '' ? null : Number(v)
}
function setCsvSpace(v: unknown) {
  csvSpace.value = asNullableNumber(v)
  onCsvTarget()
}
function setCsvList(v: unknown) {
  csvList.value = asNullableNumber(v)
  onCsvTarget()
}
// Los espacios pueden llegar después de abrir la página: el primero por defecto.
watch(
  () => ws.tree,
  (tree) => {
    if (csvSpace.value === null || !tree.some((s) => s.id === csvSpace.value)) csvSpace.value = tree[0]?.id ?? null
  },
  { immediate: true },
)

async function onFile(e: Event) {
  const input = e.target as HTMLInputElement
  const f = input.files?.[0]
  input.value = ''
  if (!f) return
  const text = await f.text()
  if (looksLikeElyptiaExport(text)) {
    let data: unknown
    try {
      data = JSON.parse(text)
    } catch {
      toast('El archivo JSON está dañado', 'error')
      return
    }
    busy.value = true
    const preview = await guard(() => api.importJson(data, true))
    busy.value = false
    if (preview) file.value = { kind: 'json', name: f.name, data, preview }
  } else {
    file.value = { kind: 'csv', name: f.name, text, preview: null }
    await previewCsv()
  }
}

async function previewCsv() {
  const f = file.value
  if (!f || f.kind !== 'csv') return
  if (csvSpace.value === null) {
    f.error = 'Crea primero un espacio donde importar las tareas.'
    return
  }
  busy.value = true
  try {
    f.preview = await api.importCsv(f.text, { space_id: csvSpace.value, list_id: csvList.value, dry_run: true })
    f.error = undefined
  } catch (e) {
    f.preview = null
    f.error = e instanceof Error ? e.message : String(e)
  }
  busy.value = false
}

async function confirmImport() {
  const f = file.value
  if (!f) return
  busy.value = true
  if (f.kind === 'json') {
    const r = await guard(() => api.importJson(f.data, false))
    if (r) f.result = r
  } else if (csvSpace.value !== null) {
    const r = await guard(() => api.importCsv(f.text, { space_id: csvSpace.value!, list_id: csvList.value, dry_run: false }))
    if (r) f.result = r
  }
  busy.value = false
  await ws.refresh()
  void ws.settle()
}

function onCsvTarget() {
  if (csvSpaceTree.value && !csvSpaceTree.value.lists.some((l) => l.id === csvList.value)) csvList.value = null
  void previewCsv()
}

// ---------- ClickUp ----------
const cuToken = ref('')
const cuPreview = ref<ClickUpPreview | null>(null)
const cuTeam = ref<string | null>(null)
const cuSpaces = ref<string[]>([])
const cuComments = ref(true)
const cuDocs = ref(true)
const cuJob = ref<ImportJob | null>(null)
let poll: ReturnType<typeof setTimeout> | undefined
onBeforeUnmount(() => clearTimeout(poll))

const team = computed(() => cuPreview.value?.teams.find((t) => t.id === cuTeam.value) ?? null)
const cuTeamOptions = computed<SelectOption[]>(() =>
  (cuPreview.value?.teams ?? []).map((t) => ({ value: t.id, label: t.name })),
)
function setCuTeam(v: unknown) {
  cuTeam.value = v === null || v === undefined ? null : String(v)
  cuSpaces.value = team.value?.spaces.map((s) => s.id) ?? []
}
function toggleCuSpace(id: string, on: boolean) {
  cuSpaces.value = on ? [...new Set([...cuSpaces.value, id])] : cuSpaces.value.filter((x) => x !== id)
}
const chosen = computed(() => team.value?.spaces.filter((s) => cuSpaces.value.includes(s.id)) ?? [])
const minutes = computed(() => clickupMinutes(chosen.value, cuComments.value, cuDocs.value))

async function connectClickUp() {
  if (!cuToken.value.trim()) return
  busy.value = true
  const p = await guard(() => api.clickupPreview(cuToken.value.trim()))
  busy.value = false
  if (!p) return
  cuPreview.value = p
  cuTeam.value = p.teams[0]?.id ?? null
  cuSpaces.value = p.teams[0]?.spaces.map((s) => s.id) ?? []
}

async function startClickUp() {
  if (!cuTeam.value || !cuSpaces.value.length) return
  const r = await guard(() =>
    api.clickupImport({
      token: cuToken.value.trim(),
      team_id: cuTeam.value!,
      space_ids: cuSpaces.value,
      include_comments: cuComments.value,
      include_docs: cuDocs.value,
    }),
  )
  if (!r) return
  cuJob.value = { status: 'running', step: 'Empezando…', calls: 0, seconds: 0, report: null, error: null }
  const tick = async () => {
    const j = await api.importJob(r.job_id).catch(() => null)
    if (j) cuJob.value = j
    if (!j || j.status === 'running') poll = setTimeout(tick, 1500)
    else if (j.status === 'done') {
      cuToken.value = ''
      await ws.refresh()
      void ws.settle()
    }
  }
  poll = setTimeout(tick, 500)
}

function resetClickUp() {
  cuPreview.value = null
  cuJob.value = null
  cuSpaces.value = []
}

function goToSpace(id: number) {
  void router.push({ name: 'space', params: { spaceId: id } })
}

const fmtSeconds = (s: number) => (s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`)
</script>

<template>
  <!-- Exportar -->
  <section class="card-section">
    <h2>Exportar</h2>
    <p class="muted">Tus datos son tuyos: descárgalos cuando quieras, de un espacio o de todos.</p>
    <div class="data-scope">
      <span>Qué exportar</span>
      <SelectMenu
        :model-value="exportSpace"
        :options="exportOptions"
        label="Qué exportar"
        variant="inline"
        @update:model-value="exportSpace = asNullableNumber($event)"
      />
    </div>
    <div class="data-options">
      <a class="data-option" :href="api.exportUrl('json', exportSpace)" download>
        <Download :size="18" /><strong>Copia completa (JSON)</strong>
        <span>Todo: tareas, docs, comentarios, tiempo, historial… Se puede volver a importar aquí o en otro servidor.</span>
      </a>
      <a class="data-option" :href="api.exportUrl('csv', exportSpace)" download>
        <Download :size="18" /><strong>Tareas (CSV)</strong>
        <span>Para Excel, LibreOffice o Google Sheets. Una fila por tarea, con sus campos.</span>
      </a>
      <a class="data-option" :href="api.exportUrl('markdown', exportSpace)" download>
        <Download :size="18" /><strong>Docs (Markdown)</strong>
        <span>Un ZIP con un archivo .md por doc, en una carpeta por espacio (para Obsidian y similares).</span>
      </a>
    </div>
  </section>

  <!-- Importar un archivo -->
  <section class="card-section">
    <h2>Importar un archivo</h2>
    <p class="muted">
      Una copia de Elyptia (JSON) se importa como espacios nuevos; nunca se sobrescribe nada. Un CSV (de una hoja de
      cálculo, ClickUp, Trello, Asana…) se importa como tareas en el espacio que elijas.
    </p>
    <label class="ghost file-btn" :class="{ disabled: busy }">
      <FileUp :size="14" />Elegir archivo (.json o .csv)
      <input type="file" accept=".json,.csv,.tsv,.txt,application/json,text/csv" class="sr-only" :disabled="busy" @change="onFile" />
    </label>

    <template v-if="file?.kind === 'json'">
      <div v-if="!file.result" class="import-box">
        <p>
          <strong>{{ file.name }}</strong>: {{ file.preview.spaces.length === 1 ? 'el espacio' : 'los espacios' }}
          <strong>{{ file.preview.spaces.map((s) => s.name).join(', ') }}</strong> con {{ describeCounts(file.preview.counts) }}.
        </p>
        <p v-if="file.preview.people?.length" class="muted small">
          Personas sin acceso que se conservan como responsables: {{ file.preview.people.join(', ') }}.
        </p>
        <ul v-if="file.preview.warnings.length" class="import-warnings">
          <li v-for="w in file.preview.warnings" :key="w"><TriangleAlert :size="13" />{{ w }}</li>
        </ul>
        <div class="row-buttons">
          <button class="primary" :disabled="busy" @click="confirmImport"><Upload :size="14" />Importar como espacios nuevos</button>
          <button class="ghost" @click="file = null">Cancelar</button>
        </div>
      </div>
      <div v-else class="import-box ok">
        <p class="with-icon"><CircleCheck :size="15" />Importado: {{ describeCounts(file.result.counts) }}.</p>
        <div class="row-buttons">
          <button v-for="s in file.result.spaces" :key="s.id" class="ghost" @click="goToSpace(s.id)">Abrir «{{ s.name }}»</button>
        </div>
      </div>
    </template>

    <template v-if="file?.kind === 'csv'">
      <div v-if="!file.result" class="import-box">
        <p><strong>{{ file.name }}</strong></p>
        <div class="form-grid">
          <label>Espacio</label>
          <SelectMenu :model-value="csvSpace" :options="csvSpaceOptions" label="Espacio" @update:model-value="setCsvSpace" />
          <label>Lista</label>
          <SelectMenu :model-value="csvList" :options="csvListOptions" label="Lista" @update:model-value="setCsvList" />
        </div>
        <p v-if="file.error" class="form-error" role="alert">{{ file.error }}</p>
        <template v-if="file.preview">
          <p>
            {{ file.preview.rows }} {{ file.preview.rows === 1 ? 'fila' : 'filas' }}.
            <template v-if="file.preview.lists_created.length">Listas nuevas: {{ file.preview.lists_created.join(', ') }}.</template>
            <template v-if="file.preview.statuses_created.length">Estados nuevos: {{ file.preview.statuses_created.join(', ') }}.</template>
            <template v-if="file.preview.time_entries">{{ file.preview.time_entries }} registros de tiempo.</template>
            <template v-if="file.preview.comments">{{ file.preview.comments }} comentarios.</template>
          </p>
          <p v-if="file.preview.people_created.length" class="muted small">
            Se añadirán como personas sin acceso (aparecen como responsables, pero no pueden entrar):
            {{ file.preview.people_created.join(', ') }}.
          </p>
          <table class="simple-table csv-columns">
            <thead><tr><th>Columna del archivo</th><th>Se importa como</th></tr></thead>
            <tbody>
              <tr v-for="c in file.preview.columns" :key="c.name" :class="{ muted: c.role === 'ignored' }">
                <td>{{ c.name }}</td>
                <td>{{ c.role === 'field' ? `Campo «${c.field}»` : ROLE_LABELS[c.role] }}</td>
              </tr>
            </tbody>
          </table>
          <p class="muted small">
            Primeras tareas: {{ file.preview.sample.map((t) => t.title).join(' · ') }}
          </p>
          <ul v-if="file.preview.warnings.length || file.preview.errors.length" class="import-warnings">
            <li v-for="w in [...file.preview.warnings, ...file.preview.errors]" :key="w"><TriangleAlert :size="13" />{{ w }}</li>
          </ul>
        </template>
        <div class="row-buttons">
          <button class="primary" :disabled="busy || !file.preview" @click="confirmImport"><Upload :size="14" />Importar {{ file.preview?.rows ?? '' }} tareas</button>
          <button class="ghost" @click="file = null">Cancelar</button>
        </div>
      </div>
      <div v-else class="import-box ok">
        <p class="with-icon"><CircleCheck :size="15" />{{ file.result.created }} {{ file.result.created === 1 ? 'tarea importada' : 'tareas importadas' }}.</p>
        <ul v-if="file.result.errors.length" class="import-warnings">
          <li v-for="w in file.result.errors" :key="w"><TriangleAlert :size="13" />{{ w }}</li>
        </ul>
        <div class="row-buttons">
          <button v-if="csvSpace !== null" class="ghost" @click="goToSpace(csvSpace)">Abrir el espacio</button>
          <button class="ghost" @click="file = null">Importar otro</button>
        </div>
      </div>
    </template>
  </section>

  <!-- ClickUp -->
  <section class="card-section">
    <h2>Importar desde ClickUp</h2>
    <p class="muted">
      Trae tus espacios con carpetas, listas, estados, tareas y subtareas, campos personalizados, dependencias y,
      si quieres, comentarios y docs. Necesitas tu token personal de ClickUp: <strong>Ajustes › Apps › API Token</strong>
      (empieza por <code>pk_</code>). Solo se usa durante la importación y no se guarda.
    </p>

    <form v-if="!cuPreview" class="inline-form" @submit.prevent="connectClickUp">
      <label>
        Token de ClickUp
        <input v-model="cuToken" type="password" placeholder="pk_…" autocomplete="off" required />
      </label>
      <button class="primary" :disabled="busy"><Loader v-if="busy" :size="14" class="spin" />Conectar</button>
    </form>

    <template v-else-if="!cuJob">
      <p>Conectado como <strong>{{ cuPreview.user.username }}</strong> ({{ cuPreview.user.email }}).</p>
      <div class="form-grid">
        <label>Workspace</label>
        <SelectMenu :model-value="cuTeam" :options="cuTeamOptions" label="Workspace" @update:model-value="setCuTeam" />
      </div>
      <fieldset class="token-spaces">
        <legend>Espacios</legend>
        <div class="check-list">
          <AppCheckbox
            v-for="s in team?.spaces ?? []"
            :key="s.id"
            :model-value="cuSpaces.includes(s.id)"
            @update:model-value="toggleCuSpace(s.id, $event)"
          >
            {{ s.name }}
            <span class="muted small">· {{ s.lists }} {{ s.lists === 1 ? 'lista' : 'listas' }}, {{ s.tasks }} {{ s.tasks === 1 ? 'tarea' : 'tareas' }}</span>
          </AppCheckbox>
        </div>
      </fieldset>
      <div class="check-list">
        <AppCheckbox v-model="cuComments" label="Comentarios (más lento: una consulta por tarea)" />
        <AppCheckbox v-model="cuDocs" label="Docs" />
      </div>
      <p class="hint">
        ClickUp permite unas 100 consultas por minuto: tardará unos {{ minutes }} min. Puedes seguir usando Elyptia mientras.
        Las tareas asignadas a otras personas se importan sin responsable.
      </p>
      <div class="row-buttons">
        <button class="primary" :disabled="!cuSpaces.length" @click="startClickUp"><Upload :size="14" />Importar {{ cuSpaces.length }} {{ cuSpaces.length === 1 ? 'espacio' : 'espacios' }}</button>
        <button class="ghost" @click="resetClickUp">Cancelar</button>
      </div>
    </template>

    <div v-else class="import-box" :class="{ ok: cuJob.status === 'done' }">
      <template v-if="cuJob.status === 'running'">
        <p class="with-icon"><Loader :size="15" class="spin" />{{ cuJob.step }}</p>
        <p class="muted small">{{ cuJob.calls }} consultas a ClickUp · {{ fmtSeconds(cuJob.seconds) }}</p>
      </template>
      <template v-else-if="cuJob.status === 'done' && cuJob.report">
        <p class="with-icon"><CircleCheck :size="15" />Importado de ClickUp: {{ describeCounts(cuJob.report.counts) }}.</p>
        <ul v-if="cuJob.report.warnings.length" class="import-warnings">
          <li v-for="w in cuJob.report.warnings" :key="w"><TriangleAlert :size="13" />{{ w }}</li>
        </ul>
        <div class="row-buttons">
          <button v-for="s in cuJob.report.spaces" :key="s.id" class="ghost" @click="goToSpace(s.id)">Abrir «{{ s.name }}»</button>
          <button class="ghost" @click="resetClickUp">Listo</button>
        </div>
      </template>
      <template v-else>
        <p class="form-error" role="alert">No se pudo importar: {{ cuJob.error }}</p>
        <button class="ghost" @click="resetClickUp">Volver a intentarlo</button>
      </template>
    </div>
  </section>

  <section v-if="session.local" class="card-section">
    <h2>Pasar estos datos a un servidor</h2>
    <p class="muted">
      En la app de escritorio: menú <strong>Elyptia › Mover mis datos a un servidor…</strong> Copia todo lo de este equipo
      a tu cuenta del servidor (sin borrar nada aquí) y después puedes cambiar al servidor.
    </p>
  </section>
</template>
