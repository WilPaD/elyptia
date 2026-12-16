<script setup lang="ts">
// Editor de texto enriquecido de los docs (TipTap). Escribe @ para mencionar una tarea del espacio.
// La edición es colaborativa (Yjs por WebSocket): varias personas y los agentes a la vez.
// Sin conexión se sigue editando: el doc se guarda en el dispositivo (IndexedDB) partiendo del
// estado Yjs que mandó el servidor, así los cambios se unen sin duplicar nada al volver.
// Los docs creados sin conexión (id negativo) solo existen en el dispositivo hasta entonces.
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { EditorContent, VueRenderer, useEditor, type AnyExtension } from '@tiptap/vue-3'
import StarterKit from '@tiptap/starter-kit'
import Collaboration from '@tiptap/extension-collaboration'
import CollaborationCaret from '@tiptap/extension-collaboration-caret'
import * as Y from 'yjs'
import { WebsocketProvider } from 'y-websocket'
import { IndexeddbPersistence } from 'y-indexeddb'
import { docSocketBase, docSocketPath } from '@/lib/ydocStore'
import { forgetOtherEpochs, fromBase64, localDocName, markDirty, registerDoc } from '@/lib/ydocRegistry'
import Mention from '@tiptap/extension-mention'
import { TaskList } from '@tiptap/extension-task-list'
import { TaskItem } from '@tiptap/extension-task-item'
import { Placeholder } from '@tiptap/extensions'
import {
  Bold,
  Code,
  Heading1,
  Heading2,
  Heading3,
  Italic,
  Link as LinkIcon,
  List,
  ListChecks,
  ListOrdered,
  Minus,
  Quote,
  SquareCode,
  Strikethrough,
} from '@lucide/vue'
import { ask } from '@/composables/dialog'
import { api } from '@/lib/api'
import type { CollabStatus, TaskRef } from '@/lib/types'
import MentionList from './MentionList.vue'

const props = defineProps<{
  docId: number
  content: Record<string, unknown>
  spaceId: number
  user: { id: number; name: string } | null
  /** Estado Yjs del servidor (base64) y su época: permiten editar sin conexión. */
  ystate?: string | null
  yepoch?: string | null
}>()
const emit = defineEmits<{ openTask: [id: number]; status: [status: CollabStatus] }>()


const COLORS = ['#e11d48', '#d97706', '#16a34a', '#0891b2', '#2563eb', '#7c3aed', '#c026d3', '#ea580c']
const me = { name: props.user?.name ?? 'Yo', color: COLORS[(props.user?.id ?? 0) % COLORS.length] }

const ydoc = new Y.Doc()
// Lo que mandó el servidor (o lo guardado de la última vez): misma historia que la del servidor.
if (props.ystate) Y.applyUpdate(ydoc, fromBase64(props.ystate))
const temp = props.docId < 0
// Copia en el dispositivo: por época (si el servidor rehace el doc, la copia vieja se descarta).
const localName = temp ? localDocName(props.docId, null) : props.yepoch ? localDocName(props.docId, props.yepoch) : null
const persistence = localName ? new IndexeddbPersistence(localName, ydoc) : null
if (localName) {
  void registerDoc(localName)
  if (!temp) void forgetOtherEpochs(props.docId, localName)
}
/** Hay contenido con el que trabajar sin el servidor. */
const ready = ref(!!props.ystate)
void persistence?.whenSynced.then(() => (ready.value = true))

const provider = temp
  ? null
  : new WebsocketProvider(docSocketBase(), docSocketPath(props.docId), ydoc, {
      // Si el servidor rechaza el doc (borrado, sin acceso), no se reintenta sin fin.
      maxBackoffTime: 10_000,
    })
const synced = ref(false)
const online = ref(navigator.onLine)
const connected = ref(false)
const others = ref<string[]>([])
provider?.on('sync', (s: boolean) => {
  if (s) synced.value = true
})
provider?.on('status', ({ status }: { status: string }) => {
  connected.value = status === 'connected'
})
provider?.awareness.on('change', () => {
  const names: string[] = []
  provider.awareness.getStates().forEach((st, client) => {
    const u = (st as { user?: { name?: string } }).user
    if (client !== ydoc.clientID && u?.name) names.push(u.name)
  })
  others.value = names
})
// Lo escrito sin conexión queda pendiente de enviar (aunque se cierre el doc).
ydoc.on('update', (_u: Uint8Array, origin: unknown) => {
  if (localName && origin !== provider && origin !== persistence && !(connected.value && synced.value)) {
    void markDirty(localName, props.docId)
  }
})
/** Se puede editar: ya llegó el doc del servidor, o hay copia en el dispositivo. */
const editable = computed(() => synced.value || ready.value)
const status = computed<CollabStatus>(() => ({
  state: connected.value && synced.value ? 'live' : editable.value ? 'offline' : online.value && !temp ? 'connecting' : 'readonly',
  others: connected.value ? others.value : [],
}))
watch(status, (st) => emit('status', st), { immediate: true })
// Sin conexión del navegador: se nota antes que el cierre del WebSocket.
const onOffline = () => {
  online.value = false
  connected.value = false
}
const onOnline = () => {
  online.value = true
  if (!provider) return
  connected.value = provider.wsconnected
  if (!provider.wsconnected) provider.connect()
}
window.addEventListener('offline', onOffline)
window.addEventListener('online', onOnline)

/** Busca tareas del espacio para las menciones. */
async function findTasks(query: string): Promise<TaskRef[]> {
  try {
    const tasks = await api.tasks({ space_id: props.spaceId, q: query.trim() || undefined, include_done: true, limit: 8 })
    return tasks.map((t) => ({ id: t.id, title: t.title, list_id: t.list_id, status_name: t.status_name, status_color: t.status_color, is_done: t.is_done }))
  } catch {
    return []
  }
}

function extensions(collab: boolean): AnyExtension[] {
  return [
    // Subrayado desactivado: no tiene equivalente en Markdown (lo que ven los agentes).
    // En colaboración: deshacer lo lleva Yjs (solo los cambios propios), y sin párrafo vacío
    // automático al final (cada editor abierto añadiría el suyo).
    StarterKit.configure({
      underline: false,
      link: { openOnClick: false, autolink: true },
      undoRedo: collab ? false : undefined,
      trailingNode: collab ? false : undefined,
    }),
    ...(collab
      ? [
          Collaboration.configure({ document: ydoc, field: 'default' }),
          ...(provider ? [CollaborationCaret.configure({ provider, user: me })] : []),
        ]
      : []),
    TaskList,
    TaskItem.configure({ nested: true }),
    Placeholder.configure({ placeholder: 'Escribe algo… usa @ para mencionar una tarea' }),
    Mention.configure({
      HTMLAttributes: { class: 'mention' },
      renderText: ({ node }) => `@${node.attrs.label ?? node.attrs.id}`,
      renderHTML: ({ node, options }) => [
        'span',
        { ...options.HTMLAttributes, 'data-task-id': node.attrs.id, title: `Abrir tarea #${node.attrs.id}` },
        `@${node.attrs.label ?? node.attrs.id}`,
      ],
      suggestion: {
        char: '@',
        items: ({ query }) => findTasks(query),
        render: () => {
          let renderer: VueRenderer | null = null
          return {
            onStart: (p) => {
              renderer = new VueRenderer(MentionList, {
                props: { items: p.items, command: p.command, rect: p.clientRect?.() ?? null },
                editor: p.editor,
              })
              if (renderer.element) document.body.appendChild(renderer.element)
            },
            onUpdate: (p) => renderer?.updateProps({ items: p.items, command: p.command, rect: p.clientRect?.() ?? null }),
            onKeyDown: (p) => {
              if (p.event.key === 'Escape') {
                renderer?.destroy()
                renderer?.element?.remove()
                renderer = null
                return true
              }
              return (renderer?.ref as { onKeyDown?: (e: KeyboardEvent) => boolean } | undefined)?.onKeyDown?.(p.event) ?? false
            },
            onExit: () => {
              renderer?.element?.remove()
              renderer?.destroy()
              renderer = null
            },
          }
        },
      },
    }),
  ]
}

const live = useEditor({
  extensions: extensions(true),
  editorProps: { attributes: { class: 'prose-body', spellcheck: 'true' } },
})
/** Lo guardado (solo lectura) mientras no llega el doc en vivo. */
const saved = useEditor({
  content: props.content,
  editable: false,
  extensions: extensions(false),
  editorProps: { attributes: { class: 'prose-body' } },
})
const editor = computed(() => (editable.value ? live.value : saved.value))

watch(
  () => props.content,
  (c) => {
    const e = saved.value
    if (e && JSON.stringify(e.getJSON()) !== JSON.stringify(c)) e.commands.setContent(c, { emitUpdate: false })
  },
)

onBeforeUnmount(() => {
  window.removeEventListener('offline', onOffline)
  window.removeEventListener('online', onOnline)
  live.value?.destroy()
  saved.value?.destroy()
  provider?.destroy()
  void persistence?.destroy()
  ydoc.destroy()
})

/** Clic en una mención: abre la tarea. */
function onClick(e: MouseEvent) {
  const el = (e.target as HTMLElement).closest<HTMLElement>('[data-task-id]')
  const id = Number(el?.dataset.taskId)
  if (el && id !== 0) emit('openTask', id)
}

async function setLink() {
  const e = editor.value
  if (!e) return
  const current = (e.getAttributes('link').href as string | undefined) ?? 'https://'
  const href = await ask('Dirección del enlace (vacío para quitarlo)', current)
  if (href === null || href === '' || href === 'https://') e.chain().focus().extendMarkRange('link').unsetLink().run()
  else e.chain().focus().extendMarkRange('link').setLink({ href }).run()
}

const isActive = (name: string, attrs?: Record<string, unknown>) => editor.value?.isActive(name, attrs) ?? false
</script>

<template>
  <div v-if="editor" class="editor-toolbar" :class="{ disabled: !editable }" role="toolbar" aria-label="Formato" :inert="!editable">
    <button class="icon-btn" :class="{ on: isActive('heading', { level: 1 }) }" title="Título 1" @click="editor.chain().focus().toggleHeading({ level: 1 }).run()"><Heading1 :size="16" /></button>
    <button class="icon-btn" :class="{ on: isActive('heading', { level: 2 }) }" title="Título 2" @click="editor.chain().focus().toggleHeading({ level: 2 }).run()"><Heading2 :size="16" /></button>
    <button class="icon-btn" :class="{ on: isActive('heading', { level: 3 }) }" title="Título 3" @click="editor.chain().focus().toggleHeading({ level: 3 }).run()"><Heading3 :size="16" /></button>
    <span class="tb-sep" />
    <button class="icon-btn" :class="{ on: isActive('bold') }" title="Negrita (Ctrl B)" @click="editor.chain().focus().toggleBold().run()"><Bold :size="16" /></button>
    <button class="icon-btn" :class="{ on: isActive('italic') }" title="Cursiva (Ctrl I)" @click="editor.chain().focus().toggleItalic().run()"><Italic :size="16" /></button>
    <button class="icon-btn" :class="{ on: isActive('strike') }" title="Tachado" @click="editor.chain().focus().toggleStrike().run()"><Strikethrough :size="16" /></button>
    <button class="icon-btn" :class="{ on: isActive('code') }" title="Código" @click="editor.chain().focus().toggleCode().run()"><Code :size="16" /></button>
    <button class="icon-btn" :class="{ on: isActive('link') }" title="Enlace" @click="setLink"><LinkIcon :size="16" /></button>
    <span class="tb-sep" />
    <button class="icon-btn" :class="{ on: isActive('bulletList') }" title="Viñetas" @click="editor.chain().focus().toggleBulletList().run()"><List :size="16" /></button>
    <button class="icon-btn" :class="{ on: isActive('orderedList') }" title="Lista numerada" @click="editor.chain().focus().toggleOrderedList().run()"><ListOrdered :size="16" /></button>
    <button class="icon-btn" :class="{ on: isActive('taskList') }" title="Lista de tareas" @click="editor.chain().focus().toggleTaskList().run()"><ListChecks :size="16" /></button>
    <span class="tb-sep" />
    <button class="icon-btn" :class="{ on: isActive('blockquote') }" title="Cita" @click="editor.chain().focus().toggleBlockquote().run()"><Quote :size="16" /></button>
    <button class="icon-btn" :class="{ on: isActive('codeBlock') }" title="Bloque de código" @click="editor.chain().focus().toggleCodeBlock().run()"><SquareCode :size="16" /></button>
    <button class="icon-btn" title="Separador" @click="editor.chain().focus().setHorizontalRule().run()"><Minus :size="16" /></button>
  </div>
  <EditorContent v-if="editable" :editor="live" class="prose" @click="onClick" />
  <EditorContent v-else :editor="saved" class="prose readonly" @click="onClick" />
</template>
