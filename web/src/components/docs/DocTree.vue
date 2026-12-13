<script setup lang="ts">
// Docs de un sitio de la barra lateral (espacio, lista o doc), con sus subpáginas debajo.
import { computed } from 'vue'
import { useRoute } from 'vue-router'
import { FileText } from '@lucide/vue'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ spaceId: number; list?: number | null; parent?: number | null; depth?: number; base?: number }>()
const emit = defineEmits<{ navigate: [] }>()
const ws = useWorkspace()
const route = useRoute()

const docs = computed(() => ws.docsIn(props.spaceId, { list: props.list ?? null, parent: props.parent ?? null }))
const depth = computed(() => props.depth ?? 0)
const isOpen = (id: number) => route.name === 'doc' && Number(route.params.docId) === id
</script>

<template>
  <template v-for="doc in docs" :key="`d${doc.id}`">
    <RouterLink
      :to="{ name: 'doc', params: { docId: doc.id } }"
      class="list-row doc-row"
      :class="{ active: isOpen(doc.id) }"
      :style="{ paddingLeft: `${(base ?? (list ? 46 : 30)) + depth * 14}px` }"
      @click="emit('navigate')"
    >
      <FileText :size="14" /><span class="name">{{ doc.title }}</span>
    </RouterLink>
    <DocTree :space-id="spaceId" :parent="doc.id" :list="list" :base="base" :depth="depth + 1" @navigate="emit('navigate')" />
  </template>
</template>
