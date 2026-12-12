<script setup lang="ts">
// Avatares superpuestos de los responsables de una tarea.
import { colorFor } from '@/lib/format'
import type { UserRef } from '@/lib/types'
import AvatarBadge from './AvatarBadge.vue'

withDefaults(defineProps<{ users: UserRef[]; max?: number }>(), { max: 3 })
</script>

<template>
  <span class="assignee-stack" :title="users.map((u) => u.name).join(', ')">
    <AvatarBadge v-for="u in users.slice(0, max)" :key="u.id" :name="u.name" :color="colorFor(u.username)" round />
    <span v-if="users.length > max" class="avatar round more">+{{ users.length - max }}</span>
  </span>
</template>
