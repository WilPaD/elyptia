<script setup lang="ts">
// Editor de texto enriquecido de los docs (TipTap). Escribe @ para mencionar una tarea del espacio.
import { onBeforeUnmount, watch } from 'vue'
import { EditorContent, VueRenderer, useEditor } from '@tiptap/vue-3'
import StarterKit from '@tiptap/starter-kit'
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
import type { TaskRef } from '@/lib/types'
import MentionList from './MentionList.vue'

const props = defineProps<{ content: Record<string, unknown>; spaceId: number }>()
const emit = defineEmits<{ change: [content: Record<string, unknown>]; openTask: [id: number] }>()

/** Busca tareas del espacio para las menciones. */
async function findTasks(query: string): Promise<TaskRef[]> {
  try {
    const tasks = await api.tasks({ space_id: props.spaceId, q: query.trim() || undefined, include_done: true, limit: 8 })
    return tasks.map((t) => ({ id: t.id, title: t.title, list_id: t.list_id, status_name: t.status_name, status_color: t.status_color, is_done: t.is_done }))
  } catch {
    return []
  }
}

const editor = useEditor({
  content: props.content,
  extensions: [
    // Subrayado desactivado: no tiene equivalente en Markdown (lo que ven los agentes).
    StarterKit.configure({ underline: false, link: { openOnClick: false, autolink: true } }),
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
  ],
  editorProps: { attributes: { class: 'prose-body', spellcheck: 'true' } },
  onUpdate: ({ editor }) => emit('change', editor.getJSON() as Record<string, unknown>),
})

// Contenido nuevo desde fuera (otro doc, o cambio de un agente).
watch(
  () => props.content,
  (c) => {
    const e = editor.value
    if (e && JSON.stringify(e.getJSON()) !== JSON.stringify(c)) e.commands.setContent(c, { emitUpdate: false })
  },
)

onBeforeUnmount(() => editor.value?.destroy())

/** Clic en una mención: abre la tarea. */
function onClick(e: MouseEvent) {
  const el = (e.target as HTMLElement).closest<HTMLElement>('[data-task-id]')
  const id = Number(el?.dataset.taskId)
  if (el && id > 0) emit('openTask', id)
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
  <div v-if="editor" class="editor-toolbar" role="toolbar" aria-label="Formato">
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
  <EditorContent :editor="editor" class="prose" @click="onClick" />
</template>
