<script setup lang="ts">
// Página de un espacio: paneles, docs, sprints, automatizaciones, plantillas y miembros.
import { computed } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { FileText, LayoutDashboard, LayoutTemplate, Rocket, Settings, Users, Zap } from '@lucide/vue'
import AutomationsTab from '@/components/space/AutomationsTab.vue'
import DashboardsTab from '@/components/space/DashboardsTab.vue'
import DocsTab from '@/components/space/DocsTab.vue'
import MembersTab from '@/components/space/MembersTab.vue'
import SpaceSettings from '@/components/space/SpaceSettings.vue'
import SprintsTab from '@/components/space/SprintsTab.vue'
import TemplatesTab from '@/components/space/TemplatesTab.vue'
import AvatarBadge from '@/components/ui/AvatarBadge.vue'
import { useWorkspace } from '@/stores/workspace'

const ws = useWorkspace()
const route = useRoute()
const router = useRouter()

const TABS = [
  { key: 'dashboards', label: 'Paneles', icon: LayoutDashboard },
  { key: 'docs', label: 'Docs', icon: FileText },
  { key: 'sprints', label: 'Sprints', icon: Rocket },
  { key: 'automations', label: 'Automatizaciones', icon: Zap },
  { key: 'templates', label: 'Plantillas', icon: LayoutTemplate },
  { key: 'members', label: 'Miembros', icon: Users },
  { key: 'settings', label: 'Ajustes', icon: Settings },
] as const

const spaceId = computed(() => Number(route.params.spaceId))
const tab = computed(() => (route.params.tab as string | undefined) || 'dashboards')
const space = computed(() => ws.findSpace(spaceId.value))

function go(key: string) {
  void router.replace({ name: 'space', params: { spaceId: spaceId.value, tab: key }, query: { task: route.query.task } })
}
</script>

<template>
  <header id="header" data-tauri-drag-region="deep">
    <div id="crumbs">
      <template v-if="space">
        <AvatarBadge :name="space.name" :color="space.color" />
        <span class="list-name">{{ space.name }}</span>
      </template>
    </div>
    <div class="tabs-row">
      <div class="tabs" role="tablist">
        <button v-for="t in TABS" :key="t.key" role="tab" :class="{ active: tab === t.key }" @click="go(t.key)">
          <component :is="t.icon" :size="15" />{{ t.label }}
        </button>
      </div>
    </div>
  </header>
  <section id="content">
    <div v-if="ws.loaded && !space" class="empty">
      <h2>No se encuentra el espacio</h2>
      <p>Puede que se haya eliminado o que no tengas acceso.</p>
      <button class="primary" @click="router.push({ name: 'home' })">Volver al inicio</button>
    </div>
    <template v-else-if="space">
      <DashboardsTab v-if="tab === 'dashboards'" :space-id="space.id" />
      <DocsTab v-else-if="tab === 'docs'" :space-id="space.id" />
      <SprintsTab v-else-if="tab === 'sprints'" :space-id="space.id" />
      <AutomationsTab v-else-if="tab === 'automations'" :space-id="space.id" />
      <TemplatesTab v-else-if="tab === 'templates'" :space-id="space.id" />
      <MembersTab v-else-if="tab === 'members'" :space-id="space.id" />
      <SpaceSettings v-else-if="tab === 'settings'" :space-id="space.id" />
    </template>
  </section>
</template>
