<script setup lang="ts">
// Ajustes de un espacio: General, Acceso (miembros e invitaciones), Permisos y Desarrollo.
import { computed, ref, watch } from 'vue'
import { CheckCheck, Code, Settings } from '@lucide/vue'
import MembersTab from '@/components/space/MembersTab.vue'
import { guard, toast } from '@/composables/toast'
import { useWorkspace } from '@/stores/workspace'

const props = defineProps<{ spaceId: number }>()
const ws = useWorkspace()
const space = computed(() => ws.findSpace(props.spaceId))
const canManage = computed(() => space.value?.role === 'owner')

type Section = 'general' | 'access' | 'permissions' | 'development'
const section = ref<Section>('general')
const SECTIONS: { key: Section; label: string }[] = [
  { key: 'general', label: 'General' },
  { key: 'access', label: 'Acceso' },
  { key: 'permissions', label: 'Permisos' },
  { key: 'development', label: 'Desarrollo' },
]

const name = ref('')
const color = ref('#14b8a6')
const instructions = ref('')
watch(
  () => space.value,
  (s) => {
    if (!s) return
    name.value = s.name
    color.value = s.color
    instructions.value = s.agent_instructions
  },
  { immediate: true },
)

async function saveGeneral() {
  if (!space.value || !name.value.trim()) return
  const res = await guard(() =>
    ws.editSpace(space.value!.id, {
      name: name.value.trim(),
      color: color.value,
      agent_instructions: instructions.value,
    }),
  )
  if (res) toast('Espacio guardado')
}
</script>

<template>
  <div class="page" style="max-width: 840px">
    <div v-if="ws.loaded && !space" class="empty"><h2>No se encuentra el espacio</h2></div>
    <template v-else-if="space">
      <div class="tabs-row" style="padding: 0; margin-bottom: 20px">
        <div class="tabs" role="tablist">
          <button
            v-for="t in SECTIONS"
            :key="t.key"
            role="tab"
            :class="{ active: section === t.key }"
            @click="section = t.key"
          >
            <Settings v-if="t.key === 'general'" :size="14" />
            <CheckCheck v-else-if="t.key === 'permissions'" :size="14" />
            <Code v-else-if="t.key === 'development'" :size="14" />
            {{ t.label }}
          </button>
        </div>
      </div>

      <template v-if="section === 'general'">
        <section class="card-section">
          <h2>General</h2>
          <p v-if="!canManage" class="muted">
            Solo el propietario o gestor del espacio puede cambiar estos ajustes. Puedes consultarlos,
            pero no editarlos.
          </p>
          <form class="form-grid" @submit.prevent="saveGeneral">
            <label>Nombre</label>
            <input v-model="name" required :disabled="!canManage" />
            <label>Color</label>
            <input v-model="color" type="color" :disabled="!canManage" />
            <label>Instrucciones para agentes</label>
            <textarea
              v-model="instructions"
              rows="4"
              :disabled="!canManage"
              placeholder="Lo que los agentes deben saber al trabajar en este espacio"
            />
            <div />
            <div v-if="canManage">
              <button class="primary" :disabled="!name.trim()">Guardar</button>
            </div>
          </form>
        </section>
      </template>

      <template v-else-if="section === 'access'">
        <MembersTab :space-id="space.id" />
      </template>

      <template v-else-if="section === 'permissions'">
        <section class="card-section">
          <h2>Permisos del espacio</h2>
          <p class="muted">
            En este espacio tienes el rol <strong>{{ space.role === 'owner' ? 'Propietario' : 'Editor' }}</strong>.
          </p>
          <ul class="muted small">
            <li><strong>Propietario:</strong> gestiona el espacio, sus miembros, ajustes y todo su contenido.</li>
            <li><strong>Editor:</strong> trabaja con tareas, listas, docs, sprints, paneles y automatizaciones; no cambia los ajustes del espacio.</li>
          </ul>
          <p class="muted small">
            Los permisos funcionales del espacio de trabajo (crear espacios, gestionar miembros, etc.) se
            configuran en <RouterLink :to="{ name: 'settings', params: { section: 'workspace' } }">Ajustes › Espacio de trabajo</RouterLink>.
          </p>
        </section>
      </template>

      <template v-else>
        <section class="card-section">
          <h2>Desarrollo</h2>
          <p class="muted">
            Próximamente: conexión con repositorios Git y creación de ramas desde las tareas.
          </p>
          <span class="pill small">Próximamente</span>
        </section>
      </template>
    </template>
  </div>
</template>
