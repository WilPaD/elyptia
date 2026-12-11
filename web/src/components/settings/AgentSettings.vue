<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { Copy, KeyRound, Trash2 } from '@lucide/vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import { confirmDelete } from '@/composables/dialog'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import { copyText, fmtDateTime } from '@/lib/format'
import type { CreatedToken, TokenInfo } from '@/lib/types'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const session = useSession()
const ws = useWorkspace()

const tokens = ref<TokenInfo[]>([])
const newName = ref('')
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
  const t = await guard(() => api.createToken(name))
  if (!t) return
  created.value = t
  newName.value = ''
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

const snippet = computed(() => {
  const secret = created.value?.secret ?? '<token>'
  switch (client.value) {
    case 'claude':
      return `claude mcp add --transport http orbita ${mcpUrl} \\\n  --header "Authorization: Bearer ${secret}"`
    case 'opencode':
      return JSON.stringify(
        {
          mcp: {
            orbita: { type: 'remote', url: mcpUrl, headers: { Authorization: `Bearer ${secret}` }, enabled: true },
          },
        },
        null,
        2,
      )
    case 'codex':
      return `# ~/.codex/config.toml  (y exporta ORBITA_TOKEN=${secret})\n[mcp_servers.orbita]\nurl = "${mcpUrl}"\nbearer_token_env_var = "ORBITA_TOKEN"`
  }
  return ''
})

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
      <strong>token por agente</strong>: así cada cambio queda firmado («vía Claude Code») y puedes revocar uno sin
      afectar a los demás.
    </p>

    <form class="inline-form" @submit.prevent="create">
      <label>
        Nombre del agente
        <input v-model="newName" placeholder="p. ej. Claude Code" required maxlength="60" />
      </label>
      <button class="primary"><KeyRound :size="14" />Crear token</button>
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
        En la app de escritorio, para agentes en este mismo equipo también puedes usar <code>orbita-mcp</code>
        (stdio), que no necesita token.
      </template>
    </p>

    <table v-if="tokens.length" class="simple-table">
      <thead>
        <tr><th>Agente</th><th>Token</th><th>Creado</th><th>Último uso</th><th /></tr>
      </thead>
      <tbody>
        <tr v-for="t in tokens" :key="t.id">
          <td>{{ t.name }}</td>
          <td><code class="mono">{{ t.prefix }}…</code></td>
          <td>{{ fmtDateTime(t.created_at) }}</td>
          <td>{{ t.last_used_at ? fmtDateTime(t.last_used_at) : 'Nunca' }}</td>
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
