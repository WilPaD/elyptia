<script setup lang="ts">
import { initial } from '@/lib/format'

defineProps<{ name: string; color: string; round?: boolean }>()
</script>

<template>
  <span class="avatar" :class="{ round }" :style="{ '--c': color }">{{ initial(name) }}</span>
</template>
