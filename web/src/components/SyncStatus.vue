<script setup lang="ts">
// Estado de la sincronización: sin conexión, cambios pendientes y avisos de lo que no se aplicó.
import { computed, ref } from 'vue'
import { CloudOff, RefreshCw, TriangleAlert, X } from '@lucide/vue'
import PopoverMenu from '@/components/ui/PopoverMenu.vue'
import { syncNow } from '@/lib/api'
import { syncState } from '@/lib/offline'

const open = ref(false)
const visible = computed(() => !syncState.online || syncState.pending > 0 || syncState.syncing || syncState.notices.length > 0)

const label = computed(() => {
  const n = syncState.pending
  const changes = `${n} ${n === 1 ? 'cambio pendiente' : 'cambios pendientes'}`
  if (syncState.syncing) return `Sincronizando ${changes}…`
  if (!syncState.online) return n ? `Sin conexión · ${changes}` : 'Sin conexión · datos guardados'
  if (n) return changes
  return `${syncState.notices.length} ${syncState.notices.length === 1 ? 'aviso' : 'avisos'} de sincronización`
})

function dismiss(i: number) {
  syncState.notices.splice(i, 1)
  if (!syncState.notices.length) open.value = false
}
</script>

<template>
  <div v-if="visible" class="sync-status" :class="{ offline: !syncState.online, warn: syncState.notices.length > 0 }" role="status" aria-live="polite">
    <PopoverMenu v-model:open="open" width="300px" align="left">
      <template #trigger>
        <button class="sync-pill" @click="open = !open">
          <RefreshCw v-if="syncState.syncing" :size="14" class="spin" />
          <CloudOff v-else-if="!syncState.online" :size="14" />
          <TriangleAlert v-else :size="14" />
          <span>{{ label }}</span>
        </button>
      </template>
      <div class="sync-panel">
        <p v-if="!syncState.online" class="small">
          Puedes seguir trabajando: crear, cambiar y completar tareas y comentar. Se enviará solo cuando vuelva la
          conexión. Si alguien cambió lo mismo después, se queda su cambio.
        </p>
        <p v-else-if="syncState.pending" class="small">Enviando los cambios hechos sin conexión…</p>
        <button v-if="syncState.pending && !syncState.syncing" class="ghost small-btn" @click="syncNow">Reintentar ahora</button>
        <ul v-if="syncState.notices.length" class="sync-notices">
          <li v-for="(n, i) in syncState.notices" :key="i">
            <span>{{ n }}</span>
            <button class="icon-btn" title="Descartar aviso" @click="dismiss(i)"><X :size="12" /></button>
          </li>
        </ul>
      </div>
    </PopoverMenu>
  </div>
</template>
