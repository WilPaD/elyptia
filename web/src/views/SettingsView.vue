<script setup lang="ts">
import { computed } from 'vue'
import { useRoute } from 'vue-router'
import { ArrowLeftRight, Bell, Bot, DatabaseBackup, MonitorSmartphone, UserRound, Users } from '@lucide/vue'
import AccountSettings from '@/components/settings/AccountSettings.vue'
import AgentSettings from '@/components/settings/AgentSettings.vue'
import BackupSettings from '@/components/settings/BackupSettings.vue'
import DataSettings from '@/components/settings/DataSettings.vue'
import NotificationSettings from '@/components/settings/NotificationSettings.vue'
import SessionSettings from '@/components/settings/SessionSettings.vue'
import WorkspaceSettings from '@/components/settings/WorkspaceSettings.vue'
import { useSession } from '@/stores/session'

const route = useRoute()
const session = useSession()

const sections = computed(() =>
  [
    { id: 'account', label: 'Cuenta', icon: UserRound, show: true },
    { id: 'workspace', label: 'Espacio de trabajo', icon: Users, show: true },
    { id: 'notifications', label: 'Notificaciones', icon: Bell, show: true },
    { id: 'agents', label: 'Agentes', icon: Bot, show: true },
    { id: 'data', label: 'Importar y exportar', icon: ArrowLeftRight, show: true },
    { id: 'sessions', label: 'Sesiones', icon: MonitorSmartphone, show: !session.local },
    { id: 'backup', label: 'Copia de seguridad', icon: DatabaseBackup, show: !!session.user?.is_admin },
  ].filter((s) => s.show),
)
const current = computed(() => {
  const s = String(route.params.section || 'account')
  return sections.value.some((x) => x.id === s) ? s : 'account'
})
</script>

<template>
  <header id="header" data-tauri-drag-region="deep">
    <div id="crumbs"><span class="list-name">Ajustes</span></div>
    <div class="tabs-row">
      <nav class="tabs">
        <RouterLink
          v-for="s in sections"
          :key="s.id"
          :to="{ name: 'settings', params: { section: s.id } }"
          :class="{ active: current === s.id }"
        >
          <component :is="s.icon" :size="15" />{{ s.label }}
        </RouterLink>
      </nav>
    </div>
  </header>
  <section id="content">
    <div class="settings">
      <AccountSettings v-if="current === 'account'" />
      <WorkspaceSettings v-else-if="current === 'workspace'" />
      <NotificationSettings v-else-if="current === 'notifications'" />
      <AgentSettings v-else-if="current === 'agents'" />
      <DataSettings v-else-if="current === 'data'" />
      <SessionSettings v-else-if="current === 'sessions'" />
      <BackupSettings v-else-if="current === 'backup'" />
    </div>
  </section>
</template>
