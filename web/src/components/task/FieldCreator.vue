<script setup lang="ts">
// Crea un campo personalizado: para todo el espacio, para la carpeta o solo para la lista.
import { computed, ref } from 'vue'
import { Plus } from '@lucide/vue'
import PopoverMenu from '@/components/ui/PopoverMenu.vue'
import SelectMenu from '@/components/ui/SelectMenu.vue'
import type { SelectOption } from '@/components/ui/select'
import { guard, toast } from '@/composables/toast'
import { api } from '@/lib/api'
import { PALETTE } from '@/lib/format'
import type { CustomField, FieldKind, Folder, List } from '@/lib/types'

const props = defineProps<{ spaceId: number; list?: List | null; folder?: Folder | null }>()
const emit = defineEmits<{ created: [CustomField] }>()

const KINDS: { kind: FieldKind; label: string }[] = [
  { kind: 'text', label: 'Texto' },
  { kind: 'number', label: 'Número' },
  { kind: 'date', label: 'Fecha' },
  { kind: 'select', label: 'Selección' },
  { kind: 'checkbox', label: 'Casilla' },
  { kind: 'url', label: 'Enlace' },
  { kind: 'person', label: 'Persona' },
  { kind: 'relation', label: 'Relación con tareas' },
]

const kindOptions: SelectOption[] = KINDS.map((k) => ({ value: k.kind, label: k.label }))
const scopeOptions = computed<SelectOption[]>(() => [
  { value: 'space', label: 'En todo el espacio' },
  ...(props.folder ? [{ value: 'folder', label: `En la carpeta «${props.folder.name}»` }] : []),
  ...(props.list ? [{ value: 'list', label: `Solo en la lista «${props.list.name}»` }] : []),
])

const open = ref(false)
const name = ref('')
const kind = ref<FieldKind>('text')
const options = ref('')
/** Dónde se usa: `space`, `folder` o `list`. */
const scope = ref<'space' | 'folder' | 'list'>('space')

async function create() {
  const opts =
    kind.value === 'select'
      ? options.value
          .split(',')
          .map((o) => o.trim())
          .filter(Boolean)
          .map((o, i) => ({ name: o, color: PALETTE[i % PALETTE.length] }))
      : []
  if (kind.value === 'select' && !opts.length) {
    toast('Escribe al menos una opción', 'error')
    return
  }
  const field = await guard(() =>
    api.createField(props.spaceId, {
      name: name.value,
      kind: kind.value,
      options: opts,
      list_id: scope.value === 'list' ? props.list?.id : undefined,
      folder_id: scope.value === 'folder' ? props.folder?.id : undefined,
    }),
  )
  if (!field) return
  emit('created', field)
  name.value = ''
  options.value = ''
  kind.value = 'text'
  scope.value = 'space'
  open.value = false
}
</script>

<template>
  <PopoverMenu v-model:open="open" width="300px">
    <template #trigger="{ toggle }">
      <button class="add-inline" @click="toggle"><Plus :size="14" />Añadir campo</button>
    </template>
    <form class="stack-form pad" @submit.prevent="create">
      <label>
        Nombre
        <input v-model="name" required placeholder="p. ej. Cliente, Estimación…" />
      </label>
      <div class="form-field">
        <span>Tipo</span>
        <SelectMenu
          :model-value="kind"
          :options="kindOptions"
          label="Tipo"
          @update:model-value="kind = String($event) as FieldKind"
        />
      </div>
      <label v-if="kind === 'select'">
        Opciones
        <input v-model="options" placeholder="Separadas por comas: Acme, Globex" />
      </label>
      <div v-if="list" class="form-field">
        <span>Dónde se usa</span>
        <SelectMenu
          :model-value="scope"
          :options="scopeOptions"
          label="Dónde se usa"
          @update:model-value="scope = String($event) as 'space' | 'folder' | 'list'"
        />
      </div>
      <p v-else class="hint">El campo aparece en todas las tareas del espacio.</p>
      <div><button class="primary">Crear campo</button></div>
    </form>
  </PopoverMenu>
</template>
