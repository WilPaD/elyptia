<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { Copy, KeyRound, Trash2 } from '@lucide/vue'
import AppCheckbox from '@/components/ui/AppCheckbox.vue'
import AppRadio from '@/components/ui/AppRadio.vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import type { SelectOption } from '@/components/ui/select'
import { confirmDelete } from '@/composables/dialog'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import { copyText, describeUserAgent, fmtDateTime } from '@/lib/format'
import type { CreatedToken, TokenInfo } from '@/lib/types'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const session = useSession()
const ws = useWorkspace()

const tokens = ref<TokenInfo[]>([])
const newName = ref('')
const access = ref<'write' | 'read'>('write')
const allSpaces = ref(true)
const chosenSpaces = ref<number[]>([])
const expiresIn = ref<number | null>(null)
const accessOptions: SelectOption[] = [
  { value: 'write', label: 'Leer y modificar' },
  { value: 'read', label: 'Solo lectura' },
]
const expiryOptions: SelectOption[] = [
  { value: null, label: 'Nunca' },
  { value: 7, label: 'En 7 días' },
  { value: 30, label: 'En 30 días' },
  { value: 90, label: 'En 90 días' },
  { value: 365, label: 'En un año' },
]
const created = ref<CreatedToken | null>(null)
const client = ref<'claude' | 'opencode' | 'codex'>('claude')
const mcpUrl = `${location.origin}/mcp`

onMounted(load)

async function load() {
  tokens.value = (await guard(() => api.tokens())) ?? tokens.value
}

async function create() {
  const name = newName.value.trim()
  if (!name) return
  if (!allSpaces.value && !chosenSpaces.value.length) {
    toast('Elige al menos un espacio', 'error')
    return
  }
  const t = await guard(() =>
    api.createToken({
      name,
      read_only: access.value === 'read',
      space_ids: allSpaces.value ? null : chosenSpaces.value,
      expires_in_days: expiresIn.value,
    }),
  )
  if (!t) return
  created.value = t
  newName.value = ''
  access.value = 'write'
  allSpaces.value = true
  chosenSpaces.value = []
  expiresIn.value = null
  await load()
}

async function revoke(t: TokenInfo) {
  const ok = await confirmDelete(
    `¿Revocar «${t.name}»?`,
    'Los agentes que lo usan dejarán de tener acceso al instante.',
  )
  if (!ok) return
  await guard(() => api.revokeToken(t.id))
  if (created.value?.id === t.id) created.value = null
  await load()
}

function toggleSpace(id: number, on: boolean) {
  chosenSpaces.value = on ? [...new Set([...chosenSpaces.value, id])] : chosenSpaces.value.filter((x) => x !== id)
}

const snippet = computed(() => {
  const secret = created.value?.secret ?? '<token>'
  switch (client.value) {
    case 'claude':
      return `claude mcp add --transport http elyptia ${mcpUrl} \\\n  --header "Authorization: Bearer ${secret}"`
    case 'opencode':
      return JSON.stringify(
        {
          mcp: {
            elyptia: { type: 'remote', url: mcpUrl, headers: { Authorization: `Bearer ${secret}` }, enabled: true },
          },
        },
        null,
        2,
      )
    case 'codex':
      return `# ~/.codex/config.toml  (y exporta ELYPTIA_TOKEN=${secret})\n[mcp_servers.elyptia]\nurl = "${mcpUrl}"\nbearer_token_env_var = "ELYPTIA_TOKEN"`
  }
  return ''
})

/** "Solo lectura · Trabajo, Casa · caduca 10 ene" o "Acceso completo". */
function limits(t: TokenInfo): string[] {
  const out: string[] = []
  if (t.read_only) out.push('Solo lectura')
  if (t.space_ids) out.push(t.space_ids.map((id) => ws.findSpace(id)?.name ?? `espacio ${id}`).join(', '))
  return out
}

const expired = (t: TokenInfo) => !!t.expires_at && t.expires_at <= new Date().toISOString()

async function copy(text: string) {
  toast((await copyText(text)) ? 'Copiado' : 'No se pudo copiar')
}

// Instrucciones por espacio
const drafts = reactive<Record<number, string>>({})
function draft(spaceId: number, current: string): string {
  return drafts[spaceId] ?? current
}
async function saveInstructions(spaceId: number) {
  const text = drafts[spaceId]
  if (text === undefined) return
  const ok = await guard(() => api.updateSpace(spaceId, { agent_instructions: text }))
  if (ok) {
    delete drafts[spaceId]
    await ws.loadTree()
    toast('Instrucciones guardadas')
  }
}
</script>

<template>
  <section class="card-section">
    <h2>Conectar agentes (MCP)</h2>
    <p class="muted">
      Claude Code, OpenCode, Codex y otros agentes leen y gestionan tus tareas mediante MCP. Crea un
      <strong>token por agente</strong>: así cada cambio queda firmado («vía mi agente») y puedes revocar uno sin
      afectar a los demás.
    </p>

    <form class="token-form" @submit.prevent="create">
      <label>
        Nombre del agente
        <input v-model="newName" placeholder="p. ej. mi agente" required maxlength="60" />
      </label>
      <div class="form-field">
        <span>Permisos</span>
        <SelectMenu
          :model-value="access"
          :options="accessOptions"
          label="Permisos"
          @update:model-value="access = $event === 'read' ? 'read' : 'write'"
        />
      </div>
      <div class="form-field">
        <span>Caduca</span>
        <SelectMenu
          :model-value="expiresIn"
          :options="expiryOptions"
          label="Caduca"
          @update:model-value="expiresIn = $event === null || $event === undefined || $event === '' ? null : Number($event)"
        />
      </div>
      <fieldset class="token-spaces">
        <legend>Espacios</legend>
        <div class="check-list" role="radiogroup" aria-label="Espacios del token">
          <AppRadio
            :model-value="allSpaces"
            :value="true"
            label="Todos (también los que crees después)"
            @update:model-value="allSpaces = $event === true"
          />
          <AppRadio
            :model-value="allSpaces"
            :value="false"
            label="Solo estos:"
            @update:model-value="allSpaces = $event === true"
          />
        </div>
        <div v-if="!allSpaces" class="chip-list">
          <AppCheckbox
            v-for="s in ws.tree"
            :key="s.id"
            variant="chip"
            :model-value="chosenSpaces.includes(s.id)"
            @update:model-value="toggleSpace(s.id, $event)"
          >
            <AvatarBadge :name="s.name" :color="s.color" />{{ s.name }}
          </AppCheckbox>
        </div>
      </fieldset>
      <div><button class="primary"><KeyRound :size="14" />Crear token</button></div>
      <p class="hint">
        Un token con límites (solo lectura o algunos espacios) tampoco puede gestionar tu cuenta: ni crear otros
        tokens, ni ver tus sesiones, ni descargar la copia de seguridad.
      </p>
    </form>

    <div v-if="created" class="secret-box" role="status">
      <p>
        <strong>Token «{{ created.name }}»</strong>. Cópialo ahora: <strong>no se volverá a mostrar</strong>.
      </p>
      <div class="secret-row">
        <code class="mono">{{ created.secret }}</code>
        <button class="ghost" @click="copy(created.secret)"><Copy :size="14" />Copiar</button>
      </div>
    </div>

    <div class="snippet">
      <div class="snippet-tabs">
        <button :class="{ active: client === 'claude' }" @click="client = 'claude'">Claude Code</button>
        <button :class="{ active: client === 'opencode' }" @click="client = 'opencode'">OpenCode</button>
        <button :class="{ active: client === 'codex' }" @click="client = 'codex'">Codex</button>
        <div class="spacer" />
        <button class="icon-btn" title="Copiar" @click="copy(snippet)"><Copy :size="14" /></button>
      </div>
      <pre class="mono">{{ snippet }}</pre>
    </div>
    <p class="hint">
      Endpoint: <code>{{ mcpUrl }}</code>.
      <template v-if="session.local">
        En la app de escritorio, para agentes en este mismo equipo también puedes usar <code>elyptia-mcp</code>
        (stdio), que no necesita token.
      </template>
    </p>

    <table v-if="tokens.length" class="simple-table">
      <thead>
        <tr><th>Agente</th><th>Token</th><th>Último uso</th><th>Caduca</th><th /></tr>
      </thead>
      <tbody>
        <tr v-for="t in tokens" :key="t.id">
          <td>
            <strong>{{ t.name }}</strong>
            <div class="token-limits">
              <span v-for="l in limits(t)" :key="l" class="pill small token-pill">{{ l }}</span>
              <span v-if="!limits(t).length" class="muted small">Acceso completo</span>
            </div>
          </td>
          <td><code class="mono">{{ t.prefix }}…</code><div class="muted small">creado {{ fmtDateTime(t.created_at) }}</div></td>
          <td>
            {{ t.last_used_at ? fmtDateTime(t.last_used_at) : 'Nunca' }}
            <div v-if="t.last_used_at" class="muted small">
              {{ [t.last_used_ip, t.last_used_agent ? describeUserAgent(t.last_used_agent) : null].filter(Boolean).join(' · ') }}
            </div>
          </td>
          <td>
            <span v-if="!t.expires_at" class="muted">Nunca</span>
            <span v-else :class="{ 'danger-text': expired(t) }">{{ expired(t) ? 'Caducó' : '' }} {{ fmtDateTime(t.expires_at) }}</span>
          </td>
          <td class="right">
            <button class="icon-btn danger" title="Revocar" @click="revoke(t)"><Trash2 :size="14" /></button>
          </td>
        </tr>
      </tbody>
    </table>
    <p v-else class="muted small">Todavía no hay tokens.</p>
  </section>

  <section class="card-section">
    <h2>Instrucciones para agentes</h2>
    <p class="muted">
      Los agentes las reciben al conectarse, por espacio. Por ejemplo: «Escribe en español», «Usa la lista Backlog
      para ideas nuevas», «Comenta qué hiciste antes de completar una tarea».
    </p>
    <div v-for="s in ws.tree" :key="s.id" class="instructions">
      <div class="instructions-head"><AvatarBadge :name="s.name" :color="s.color" />{{ s.name }}</div>
      <textarea
        :value="draft(s.id, s.agent_instructions)"
        placeholder="Sin instrucciones"
        rows="3"
        @input="drafts[s.id] = ($event.target as HTMLTextAreaElement).value"
      />
      <div v-if="drafts[s.id] !== undefined && drafts[s.id] !== s.agent_instructions" class="right">
        <button class="ghost" @click="delete drafts[s.id]">Descartar</button>
        <button class="primary" @click="saveInstructions(s.id)">Guardar</button>
      </div>
    </div>
  </section>
</template>
