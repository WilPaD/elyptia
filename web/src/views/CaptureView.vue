<script setup lang="ts">
// Captura rápida: una línea → una tarea. La abre el atajo global de la app de escritorio
// (o `elyptia-desktop --capture`). Al terminar va a /capture/done, y la app oculta la ventana.
import { computed, nextTick, onMounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { CircleCheck, CirclePlus, X } from '@lucide/vue'
import markDark from '@assets/mark-icon-dark.svg'
import markLight from '@assets/mark-icon-light.svg'
import { guard } from '@/composables/toast'
import { api } from '@/lib/api'
import { localToday } from '@/lib/format'
import { parseQuickTask } from '@/lib/quickParse'
import { usePrefs } from '@/stores/prefs'
import { useSession } from '@/stores/session'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const prefs = usePrefs()
const session = useSession()
const route = useRoute()
const router = useRouter()

/** En la ventana de escritorio la cabecera propia permite arrastrar y cerrar. */
const isCaptureWindow = document.documentElement.classList.contains('is-capture')
const done = computed(() => route.name === 'capture-done')
const text = ref('')
const input = ref<HTMLInputElement | null>(null)
const busy = ref(false)

onMounted(async () => {
  if (!ws.loaded) await guard(() => ws.loadTree())
  await nextTick()
  input.value?.focus()
})

const members = computed(() => {
  const seen = new Map<number, { id: number; username: string; name: string }>()
  for (const s of ws.tree) for (const m of s.members) seen.set(m.id, m)
  return [...seen.values()]
})
const parsed = computed(() => parseQuickTask(text.value, { today: localToday(), meId: session.user?.id ?? null, members: members.value }))

/** La lista indicada con `lista:`, la última usada o la primera. */
const target = computed(() => {
  const name = parsed.value.list?.toLowerCase()
  const lists = ws.tree.flatMap((s) => s.lists)
  if (name) return lists.find((l) => l.name.toLowerCase() === name) ?? lists.find((l) => l.name.toLowerCase().startsWith(name)) ?? null
  return lists.find((l) => l.id === prefs.lastListId) ?? lists[0] ?? null
})

function finish() {
  text.value = ''
  void router.replace({ name: 'capture-done' })
}

function onEsc() {
  if (!done.value) finish()
}

async function submit() {
  const p = parsed.value
  if (!p.title || !target.value || busy.value) return
  busy.value = true
  const task = await guard(() =>
    api.createTask({
      list_id: target.value!.id,
      title: p.title,
      due_date: p.due_date,
      start_date: p.start_date,
      priority: p.priority,
      tags: p.tags.length ? p.tags : undefined,
      assignees: p.assignees.length ? p.assignees : undefined,
      recurrence: p.recurrence,
    }),
  )
  busy.value = false
  if (task) finish()
}

function again() {
  void router.replace({ name: 'capture' }).then(async () => {
    await nextTick()
    input.value?.focus()
  })
}
</script>

<template>
  <div class="capture" @keydown.esc.prevent="onEsc">
    <template v-if="!done">
      <div v-if="isCaptureWindow" class="capture-chrome" data-tauri-drag-region>
        <span class="capture-chrome-title" data-tauri-drag-region>Captura rápida</span>
        <button type="button" class="capture-close" title="Cerrar (Esc)" aria-label="Cerrar" @click="finish">
          <X :size="14" />
        </button>
      </div>
      <form class="capture-box" @submit.prevent="submit">
        <img :src="prefs.isDark ? markDark : markLight" alt="" class="capture-logo" />
        <input
          ref="input"
          v-model="text"
          class="capture-input"
          placeholder="Nueva tarea… (vence:mañana, !alta, #etiqueta, lista:Nombre)"
          aria-label="Nueva tarea"
          autocomplete="off"
        />
        <button class="primary" :disabled="!parsed.title || !target || busy"><CirclePlus :size="15" />Crear</button>
      </form>
      <div class="capture-hint">
        <span v-if="target">en <strong>{{ target.name }}</strong></span>
        <span v-else-if="parsed.list" class="danger-text">no existe la lista «{{ parsed.list }}»</span>
        <span v-for="c in parsed.chips" :key="c" class="palette-chip">{{ c }}</span>
        <span class="spacer" />
        <span>Enter para crear · Esc para cerrar</span>
      </div>
    </template>
    <div v-else class="capture-done">
      <CircleCheck :size="18" class="capture-done-icon" />Tarea creada.
      <button class="link" @click="again">Crear otra</button>
    </div>
  </div>
</template>
